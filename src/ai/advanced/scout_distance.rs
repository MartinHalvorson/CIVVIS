//! Recon units spend their free turns opening distant frontiers.
use std::cell::RefCell;

use super::*;

#[derive(Default)]
struct RivalLeadScratch {
    seen_words: Vec<u64>,
    dirty_words: Vec<usize>,
}

thread_local! {
    static RIVAL_LEAD_SCRATCH: RefCell<RivalLeadScratch> = RefCell::new(RivalLeadScratch::default());
}

/// How far from a met major's unattributed ground the lead scout reads the
/// fog for its cities. A tile is owned by a city at most a few rings away.
const RIVAL_LEAD_RADIUS: i32 = 3;

impl AdvancedAi {
    /// The fog nearest `uid` beside ground a met major owns whose city we
    /// have never seen (`Game::unseen_major_borders`), for the one lead scout.
    ///
    /// ★★★ A RIVAL WITH NO KNOWN CITY CANNOT BE COUNTERED. Live King
    /// civvis-20261003T152830Z (game 40) read Kongo's culture clock at 75 to
    /// 89 from turn 108 and could not act on it: `conquest_denial_actionable`
    /// needs a city of theirs, and the first Kongo city was seen at 140, a
    /// turn before Kongo won. In civvis-20261003T162445Z (game 42) the
    /// Ottomans, who won on Religion at 137, were never located, though their
    /// ground was seen at turn 70 thirteen tiles from Cuenca. Both games' free
    /// scouts swept the generic nearest frontier. A native board has no such
    /// ground, so only the live seat follows a lead.
    pub(super) fn rival_lead_goal(&self, g: &Game, pid: usize, uid: u32) -> Option<Pos> {
        if let Some(goal) = self.assigned_capital_scout_goal(g, pid, uid) {
            return Some(goal);
        }
        // `first-capital-walks-the-one-landmass`: see that module.
        if let Some(goal) = self.first_capital_corridor_goal(g, pid, uid) {
            return Some(goal);
        }
        if g.unseen_major_borders.is_empty() {
            return None;
        }
        // One scout follows the lead; any other keeps the ordinary sweep.
        let lead = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|other| self.distance_scout_available(g, pid, *other));
        if lead != Some(uid) {
            return None;
        }
        let explored = &g.players[pid].explored;
        let origin = g.units[&uid].pos;
        let dead_borrow = self.base.explore_dead.borrow();
        let dead_for_uid = dead_borrow.get(&uid);
        let tile_words = g.map.tiles.len().div_ceil(64);
        let charted_goal = self.base.charted_fog_goal;
        let mut candidates: Vec<Pos> = Vec::new();
        let mut best: Option<(i32, Pos)> = None;
        RIVAL_LEAD_SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            if scratch.seen_words.len() < tile_words {
                scratch.seen_words.resize(tile_words, 0);
            }
            let RivalLeadScratch {
                seen_words,
                dirty_words,
            } = &mut *scratch;
            dirty_words.clear();
            for &border in &g.unseen_major_borders {
                g.map.for_each_disk(border, RIVAL_LEAD_RADIUS, |pos| {
                    if explored.contains(&pos) {
                        return;
                    }
                    let Some(idx) = g.map.tiles.index_of(pos) else {
                        return;
                    };
                    let word = idx >> 6;
                    let mask = 1u64 << (idx & 63);
                    if seen_words[word] & mask != 0 {
                        return;
                    }
                    if seen_words[word] == 0 {
                        dirty_words.push(word);
                    }
                    seen_words[word] |= mask;
                    if dead_for_uid
                        .and_then(|goals| goals.get(&pos))
                        .is_some_and(|expiry| *expiry > g.turn)
                    {
                        return;
                    }
                    if !g.unit_can_traverse(uid, pos) {
                        return;
                    }
                    if charted_goal {
                        candidates.push(pos);
                    } else {
                        let key = (g.wdist(origin, pos), pos);
                        if best.is_none_or(|cur| key < cur) {
                            best = Some(key);
                        }
                    }
                });
            }
            for &word in dirty_words.iter() {
                seen_words[word] = 0;
            }
            dirty_words.clear();
        });
        drop(dead_borrow);
        if charted_goal {
            // Inside `settle-sooner`: the lead is held while it stands and is
            // taken by the charted walk. See `ai/charted_fog_goal.rs`.
            return self.base.charted_lead_goal(g, pid, uid, &candidates);
        }
        best.map(|(_, pos)| pos)
    }

    /// Execute the Board's named reconnaissance with its existing safe route.
    /// A held generic frontier must not consume a native Science-denial Scout
    /// just because this expedition does not seek a Domination capital.
    fn assigned_capital_scout_goal(&self, g: &Game, pid: usize, uid: u32) -> Option<Pos> {
        if !self.objective_board {
            return None;
        }
        let force = self.objective_board_state.forces.iter().find(|force| {
            matches!(
                force.objective_key,
                super::objective_board::ObjectiveKey::FindCapital(_)
            ) && force.units.contains(&uid)
        })?;
        let super::objective_board::ObjectiveKey::FindCapital(rival) = force.objective_key else {
            return None;
        };
        let native_denial = pid == crate::game::MIRRORED_SEAT
            && !g.host_observed.is_empty()
            && self.denial_racer(g, pid) == Some(rival);
        // `duel-scout-charts-the-rival`: the duel rival's unseen cities.
        let duel_chart = self.duel_rival_to_chart(g, pid) == Some(rival);
        if !(native_denial
            || duel_chart
            || self.find_the_capital && self.unfound_capital_rivals(g, pid).contains(&rival))
            || !(g.is_at_war(pid, rival)
                || g.players[rival]
                    .open_borders_until
                    .get(&pid)
                    .is_some_and(|until| *until > g.turn))
        {
            return None;
        }
        let dead = self.base.explore_dead.borrow();
        let usable = |pos: Pos| {
            !g.players[pid].explored.contains(&pos)
                && g.unit_can_traverse(uid, pos)
                && !dead
                    .get(&uid)
                    .and_then(|goals| goals.get(&pos))
                    .is_some_and(|expiry| *expiry > g.turn)
        };
        let goal = if usable(force.aimed_at) {
            Some(force.aimed_at)
        } else if native_denial {
            // Keep the replacement within the named route's local search
            // area. A dead sea-facing medoid must not stall it or steal a
            // scout for a different rival's frontier.
            let uid_pos = g.units[&uid].pos;
            let mut best: Option<((i32, i32, Pos), Pos)> = None;
            g.map.for_each_disk(force.aimed_at, 2, |pos| {
                let key = (g.wdist(force.aimed_at, pos), g.wdist(uid_pos, pos), pos);
                if best.is_none_or(|(cur, _)| key < cur) && usable(pos) {
                    best = Some((key, pos));
                }
            });
            best.map(|(_, pos)| pos)
        } else {
            self.find_capital_goal(g, pid, rival)
                .filter(|pos| usable(*pos))
        }?;
        let objective = if native_denial {
            "launch sites"
        } else if duel_chart && !self.unfound_capital_rivals(g, pid).contains(&rival) {
            "unseen cities"
        } else {
            "original capital"
        };
        think!(self.journal(), Military, Detail,
            "{} {uid} has a named reconnaissance assignment", g.units[&uid].kind;
            "force #{} seeks {}'s {objective} at unexplored {goal:?} through open ground",
            force.id, g.players[rival].civ; goal);
        Some(goal)
    }

    /// Existing civilian protection is honored; routine posts cannot recruit
    /// the explorer. The production exploration switch preserves frozen AIs.
    pub(super) fn distance_scout_available(&self, g: &Game, pid: usize, uid: u32) -> bool {
        self.base.explore_commit
            && !g.is_arena()
            && !self.base.minor
            && !self.base.barb
            && g.units.get(&uid).is_some_and(|unit| {
                unit.owner == pid
                    && BasicAi::unit_doctrine(g, uid) == UnitDoctrine::Recon
                    && unit.linked_to.is_none()
                    && !self.guard_is_bound_to_any_settler(uid)
                    && !self.builder_guard_reserved(uid)
            })
    }

    /// A known vantage is not a frontier to explore, so use the host-aware
    /// move path directly for the board's one assigned spotter. This also
    /// lets a healthy helicopter or cavalry body take the job.
    pub(super) fn native_capital_observer_step(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
    ) -> Option<bool> {
        if !self.find_the_capital
            || !self.objective_board
            || g.host_observed.is_empty()
            || !super::find_the_capital::NATIVE_FINISH_SIGHT_WINDOW
                .contains(&g.max_turns.saturating_sub(g.turn))
        {
            return None;
        }
        let force = self.objective_board_state.forces.iter().find(|force| {
            matches!(
                force.objective_key,
                super::objective_board::ObjectiveKey::SpotCapital(_, spotter) if spotter == uid
            ) && force.units.contains(&uid)
        })?;
        let super::objective_board::ObjectiveKey::SpotCapital(rival, _) = force.objective_key
        else {
            return None;
        };
        let cid = self.native_fogged_finishing_capital(g, pid)?;
        let city = &g.cities[&cid];
        let goal = force.aimed_at;
        if city.owner != rival
            || !self.native_spotter_available(g, pid, uid)
            || !g.unit_would_see_from(uid, goal, city.pos)
        {
            return None;
        }
        let origin = g.units[&uid].pos;
        let step = g.route_step(uid, goal, 0)?;
        if !g.can_move(uid, step)
            || self.base.priced_risk_refuses(g, uid, origin, step)
            || g.city_at(step)
                .is_some_and(|cid| g.cities[&cid].owner != pid)
            || g.unit_ids_at(step).iter().any(|other| {
                let unit = &g.units[other];
                unit.owner != pid && g.is_at_war(pid, unit.owner)
            })
        {
            return None;
        }
        let name = city.name.clone();
        if !self.base.tactical_apply_move(g, pid, uid, step) {
            return None;
        }
        think!(self.journal(), Military, Decision,
            "{} {uid} moves to spot {}", g.units[&uid].kind, name;
            "the last capital is known but in fog, and an in-range bomber still needs native sight; observation post {goal:?}"; step);
        Some(true)
    }

    pub(super) fn distance_scout_step(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
    ) -> Option<bool> {
        if let Some(acted) = self.native_capital_observer_step(g, pid, uid) {
            return Some(acted);
        }
        if !self.distance_scout_available(g, pid, uid) {
            return None;
        }
        // The existing explorer keeps its frontier commitment, separates from
        // other scouts, and routes around known threats. When no exploration
        // route remains, the ordinary fallback may use the idle unit.
        let before = g.units[&uid].pos;
        // See `rival_lead_goal`: the lead becomes the explorer's held goal,
        // so its routing, threat checks and dead-goal retirement still apply.
        // `first-capital-strikes-the-open-window`: with no lead, the search
        // for a first capital is held the same way (see that module).
        let lead = self.rival_lead_goal(g, pid, uid);
        let search = if lead.is_none() {
            self.first_capital_search_goal(g, pid, uid)
        } else {
            None
        };
        if let Some(goal) = lead.or(search) {
            let fresh = self
                .base
                .explore_goal
                .borrow()
                .get(&uid)
                .is_none_or(|(held, _)| *held != goal);
            self.base
                .explore_goal
                .borrow_mut()
                .insert(uid, (goal, g.turn));
            if fresh && lead.is_some() {
                think!(self.journal(), Military, Detail,
                    "{} {uid} looks for an unseen rival's cities", g.units[&uid].kind;
                    "a met major's ground at {goal:?} has no city we know of; the lead scout heads for the fog beside it"; goal);
            }
        }
        let acted = self.explorer_turn(g, pid, uid)?;
        if acted && g.units.get(&uid).is_some_and(|unit| unit.pos != before) {
            let at = g.units[&uid].pos;
            think!(self.journal(), Military, Detail,
                "{} {uid} explores beyond home", g.units[&uid].kind;
                "a free recon unit follows its exploration route before routine military assignments"; at);
        }
        Some(acted)
    }
}

#[cfg(test)]
mod tests;
