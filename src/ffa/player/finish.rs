//! Compare achievable finishes on the acting seat's board. Keep the economy
//! going when no victory is in reach. A single good turn is rarely a reason
//! to give up a plan that has already cost districts and research.
use super::{races::Finish, Game};
use civvis::ai::{AdvancedAi, VictoryTarget};
use civvis::game::{EmpireReading, Item, VictoryRaces, DIPLOMATIC_VICTORY_POINTS};
use std::collections::BTreeMap;
use VictoryTarget::*;

mod prophet;

#[derive(Default)]
pub(super) struct Choice {
    reviewed: Option<u32>,
    pending: Option<(VictoryTarget, u32)>,
    faith_opening: bool,
}

#[derive(Clone, Copy, Debug)]
struct Route {
    target: VictoryTarget,
    turns: u32,
}

impl Choice {
    pub(super) fn review(
        &mut self,
        v: &Game,
        pid: usize,
        table: &BTreeMap<usize, Finish>,
        ai: &mut AdvancedAi,
    ) {
        if ai.forced_target_player().is_some() {
            self.pending = None;
            self.faith_opening = false;
            return;
        }
        let Some(ours) = table.get(&pid) else { return };
        let limit = v.turn_limit().map(|t| t.saturating_sub(v.turn));
        let urgent = table.values().any(|f| f.soon) || limit.is_some_and(|t| t <= 10);
        if self.reviewed == Some(v.turn) || !urgent && (v.turn < 25 || !v.turn.is_multiple_of(5)) {
            return;
        }
        self.reviewed = Some(v.turn);
        let _memo = v.query_memo();
        let deadline = table
            .iter()
            .filter(|(i, _)| **i != pid)
            .filter_map(|(_, f)| {
                f.flight_turns
                    .into_iter()
                    .chain(f.visitor_turns.filter(|_| f.tourism))
                    .min()
            })
            .min();
        let current = ai.victory_target();
        self.faith_opening &= current == Some(Religion);
        let r = v.victory_races(pid, 0);
        let routes = if urgent || v.turn >= 40 {
            routes(v, pid, ours, limit, &r)
        } else {
            Vec::new()
        };
        let proposal = if !routes.is_empty() {
            earlier(current, &routes, deadline)
        } else if (25..=85).contains(&v.turn)
            && !v.at_war_with_a_major(pid)
            && !table.values().any(|f| f.closing)
            && limit.is_none_or(|t| t > 65)
        {
            let target = match current {
                Some(Science) if table.len() >= 3 => {
                    let us = v.empire_reading(pid);
                    if v.turn <= 40 && open_faith(v, pid, table, &r, &us) {
                        Some(Religion)
                    } else if v.turn >= 40 && table.len() >= 4 {
                        invest(v, pid, table, &r, &us)
                    } else {
                        None
                    }
                }
                Some(Religion) if self.faith_opening && v.turn >= 55 => {
                    fallback(v, pid, table, &r, &v.empire_reading(pid))
                }
                _ => None,
            };
            target.map(|target| (target, false))
        } else {
            None
        };
        if let Some(target) = self.confirm(v.turn, proposal) {
            self.faith_opening = target == Religion && v.turn <= 40;
            ai.retarget(target);
        }
    }

    fn confirm(
        &mut self,
        turn: u32,
        proposal: Option<(VictoryTarget, bool)>,
    ) -> Option<VictoryTarget> {
        let pending = self.pending.take();
        let (target, urgent) = proposal?;
        if urgent {
            return Some(target);
        }
        // Extra reviews during an emergency cannot confirm a plan twice
        // on the same turn. Discard evidence from before a long gap.
        let since = pending
            .filter(|&(t, start)| t == target && turn <= start + 5)
            .map_or(turn, |(_, start)| start);
        if turn == since + 5 {
            return Some(target);
        }
        self.pending = Some((target, since));
        None
    }
}

// Return a change and whether it needs immediate action.
fn earlier(
    current: Option<VictoryTarget>,
    routes: &[Route],
    deadline: Option<u32>,
) -> Option<(VictoryTarget, bool)> {
    let best = routes
        .iter()
        .min_by_key(|r| (r.turns, Some(r.target) != current))?;
    if Some(best.target) == current || deadline.is_some_and(|t| best.turns >= t) {
        return None;
    }
    let staying = routes.iter().find(|r| Some(r.target) == current);
    let last_chance = deadline.is_some_and(|t| t <= 15 && staying.is_none_or(|r| r.turns >= t));
    // Allow for the cost of changing course. A smaller lead matters
    // when it is the only route ahead of an observable rival finish.
    if !last_chance && staying.is_some_and(|r| r.turns <= best.turns + 6) {
        return None;
    }
    Some((best.target, best.turns <= 10 || last_chance))
}

// Before foreign tourists arrive, compare the economy with known rivals.
// A shortfall in research alone says nothing about alternative finishes.
fn invest(
    v: &Game,
    pid: usize,
    table: &BTreeMap<usize, Finish>,
    r: &VictoryRaces,
    us: &EmpireReading,
) -> Option<VictoryTarget> {
    let enabled = v.effective_victory_conditions();
    if us.production < 1.5 * f64::from(v.turn) {
        return None;
    }
    let field = Field::read(v, pid, table, r, us);
    if enabled.religious
        && field.researchers > 0
        && us.faith >= us.science
        && us.faith >= f64::from(v.turn) * 0.4
        && can_spread(v, pid, us.faith)
    {
        return Some(Religion);
    }
    (enabled.culture && field.favors_culture(v.turn, r, us)).then_some(Culture)
}

// In a field with no founder yet, waiting for Holy Sites to produce
// most of the empire's income can miss the entire Prophet race.
fn open_faith(
    v: &Game,
    pid: usize,
    table: &BTreeMap<usize, Finish>,
    r: &VictoryRaces,
    us: &EmpireReading,
) -> bool {
    if !v.effective_victory_conditions().religious
        || v.religions_founded() != 0
        || !v.great_person_class_earnable(pid, "prophet")
        || us.production < f64::from(v.turn)
        || v.player_city_ids(pid).len() < 3
        || Field::read(v, pid, table, r, us).researchers == 0
    {
        return false;
    }
    // Without Faith to pay for spreaders, require one outstanding site
    // and a second city that could support it.
    let mut cities = 0;
    let mut best = 0_f64;
    for city in v.player_city_ids(pid) {
        let Some(yield_here) = prophet::sites(v, pid, city)
            .map(|(_, faith)| faith)
            .reduce(f64::max)
        else {
            continue;
        };
        cities += 1;
        best = best.max(yield_here);
        if us.faith >= 0.5 * us.science || cities >= 2 && best >= 4. {
            return true;
        }
    }
    false
}

// Check whether the opening has produced Prophet points or a foreign
// majority. The ordinary planner handles exhaustion of the Prophet pool.
fn fallback(
    v: &Game,
    pid: usize,
    table: &BTreeMap<usize, Finish>,
    r: &VictoryRaces,
    us: &EmpireReading,
) -> Option<VictoryTarget> {
    let player = &v.players[pid];
    if player.prophet_pending {
        return None;
    }
    if let Some(faith) = player.religion.as_deref() {
        // Expansion takes time. If it stalls at home, a strong Culture
        // economy can still spend the Faith on tourism. One majority
        // may already be abroad even if the home empire is divided.
        let home = usize::from(v.civ_follows_religion(pid, faith));
        if v.turn < 70 || r.converted_civs > home {
            return None;
        }
    } else if v
        .great_person_points_per_turn(pid)
        .get("prophet")
        .is_some_and(|&rate| rate > 0.)
    {
        return None;
    }
    let enabled = v.effective_victory_conditions();
    if enabled.culture
        && table.len() >= 4
        && us.production >= 1.5 * f64::from(v.turn)
        && Field::read(v, pid, table, r, us).favors_culture(v.turn, r, us)
    {
        return Some(Culture);
    }
    (player.religion.is_none() && enabled.science).then_some(Science)
}

#[derive(Default)]
struct Field {
    known: usize,
    researchers: usize,
    cultural_rivals: usize,
    top_culture: f64,
}

impl Field {
    fn read(
        v: &Game,
        pid: usize,
        table: &BTreeMap<usize, Finish>,
        r: &VictoryRaces,
        us: &EmpireReading,
    ) -> Self {
        let mut field = Self::default();
        for i in table.keys().copied().filter(|&i| i != pid) {
            // The ribbon includes cities outside our sight. Match the public
            // rates on this view, and never count a missing report as zero.
            let Some(report) = v.yield_correction(i) else {
                continue;
            };
            let mut rate = v.player_yield_extras(i);
            for city in v.player_city_ids(i) {
                rate.add(v.city_yields(city));
            }
            rate.add(report);
            field.known += 1;
            field.top_culture = field.top_culture.max(rate.culture);
            if rate.culture >= rate.science && rate.culture >= 0.5 * f64::from(v.turn) {
                field.cultural_rivals += 1;
            }
            if rate.science > 1.15 * us.science
                && v.observed_public_empire_stats
                    .get(&i)
                    .and_then(|s| s.techs)
                    .is_some_and(|t| t >= r.techs)
            {
                field.researchers += 1;
            }
        }
        field
    }

    fn favors_culture(&self, turn: u32, r: &VictoryRaces, us: &EmpireReading) -> bool {
        // Hold both reviews to the same domestic standard. A growing
        // visitor target can invalidate the last review even if none
        // of the cultural rivals we know is especially strong.
        if r.domestic_tourists * 5 < r.rival_domestic * 4 {
            return false;
        }
        // Give the first Campuses time to change the research standings.
        // Take the first reading at 50, so the earliest commitment is 55.
        // Later even a researcher can generate considerable Culture.
        let age = f64::from(turn);
        let opportunity = match turn {
            50..=65 => self.cultural_rivals <= 1 && self.researchers >= 1,
            70..=85 => self.researchers >= 2,
            _ => false,
        };
        if opportunity
            && self.known >= 5
            && us.production >= 1.8 * age
            && us.culture >= 0.35 * age
            && us.culture >= 0.8 * us.science.max(self.top_culture)
        {
            return true;
        }
        // A large cultural advantage can justify the investment even if
        // research is competitive. A close second needs a reason to leave.
        let advantage = us.culture >= 1.25 * us.science && r.domestic_tourists > r.rival_domestic;
        (self.researchers > 0 || advantage)
            && (self.cultural_rivals < 3 || us.culture >= 0.8 * self.top_culture)
            && turn >= 55
            && us.culture >= us.science
            && us.culture >= 0.5 * age
    }
}

fn can_spread(v: &Game, pid: usize, faith: f64) -> bool {
    let p = &v.players[pid];
    if let Some(religion) = p.religion.as_deref() {
        return v.civ_follows_religion(pid, religion)
            && v.player_city_ids(pid).iter().any(|&city| {
                v.unit_purchase_cost(pid, city, "missionary", "faith")
                    .is_some_and(|cost| cost <= 3. * faith)
            });
    }
    // Waiting for several conversions before pursuing a Prophet can
    // forfeit every founding slot. Require room in the race and a
    // productive legal site, or actual progress toward the Prophet.
    if p.prophet_pending {
        return true;
    }
    if v.turn > 65
        || !v.great_person_class_earnable(pid, "prophet")
        || v.religions_founded() + 2 > v.max_religions()
    {
        return false;
    }
    if v.great_person_points_per_turn(pid)
        .get("prophet")
        .is_some_and(|&rate| rate > 0.)
    {
        return true;
    }
    for city in v.player_city_ids(pid) {
        let plans = v.district_adjacency_calculator(city);
        let Some(d) = plans.iter().find(|d| d.family == "holy_site") else {
            continue;
        };
        if d.sites.iter().any(|s| {
            s.yields.faith >= 3.
                && v.can_produce(
                    pid,
                    city,
                    &Item::District {
                        district: d.district,
                        pos: s.pos,
                    },
                )
        }) {
            return true;
        }
    }
    false
}

fn routes(v: &Game, pid: usize, ours: &Finish, limit: Option<u32>, r: &VictoryRaces) -> Vec<Route> {
    let enabled = v.effective_victory_conditions();
    let mut choices = Vec::new();
    for e in AdvancedAi::victory_forecasts(v, pid) {
        if !enabled.is_enabled(e.target.as_str()) {
            continue;
        }
        let eta = e.finish_turn.map(|t| (t - f64::from(v.turn)).ceil() as u32);
        let turns = match e.target {
            Science => ours.flight_turns.or(eta),
            // A rate computed from visible cities can miss much of the
            // defender's culture. Require the public gap to be shrinking.
            Culture if r.culture >= 20. && v.tourism_per_turn(pid) > 0. => ours
                .visitor_turns
                .map(|t| eta.map_or(t, |model| model.max(t))),
            // The forecast checks the cost of charges and the distance to
            // each remaining majority. Establish a foothold abroad first.
            Religion if r.converted_civs >= 2 && v.players[pid].religion.is_some() => {
                eta.map(|t| t + t / 3)
            }
            // Capitals held, sight of the remaining targets, a superior
            // army and (against walls) a way through the defenses.
            Domination if e.committed => eta.map(|t| t + t / 3),
            Diplomacy => congress(v, r.diplomatic_points),
            Score if limit.is_some_and(|t| t <= 10) && leads(v, pid) => limit,
            _ => None,
        };
        if let Some(turns) = turns {
            if turns <= 65 && limit.is_none_or(|t| turns < t || e.target == Score) {
                choices.push(Route {
                    target: e.target,
                    turns,
                });
            }
        }
    }
    choices
}

// The flat forecast promises no future points. Near the threshold, budget
// two per regular session. A session in progress has a known closing date.
fn congress(v: &Game, points: i64) -> Option<u32> {
    let left = DIPLOMATIC_VICTORY_POINTS.saturating_sub(points).max(0) as u32;
    if left > 6 {
        return None;
    }
    let interval = v.standard_duration(30);
    let first = v
        .congress
        .as_ref()
        .map_or(interval, |c| c.closes.saturating_sub(v.turn));
    Some(first + left.div_ceil(2).saturating_sub(1) * interval)
}

fn leads(v: &Game, pid: usize) -> bool {
    let ours = v.score(pid);
    v.players
        .iter()
        .filter(|p| p.id != pid && p.alive && p.is_major())
        .all(|p| v.has_met(pid, p.id) && v.score(p.id) < ours)
}

#[cfg(test)]
mod tests;
