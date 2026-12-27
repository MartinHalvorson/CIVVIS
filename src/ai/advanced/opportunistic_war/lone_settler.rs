//! `raid-takes-the-lone-settler` (opt-in, off): the raid's surprise war for
//! one unguarded Settler that a soldier of ours takes on the turn of the
//! declaration, whatever the army ratio and whatever lane the seat plays.
//!
//! ## Why
//!
//! The raid already prices an unescorted Settler and opens a bounded war for
//! it, but only on a neighbour no stronger than [`super::RAID_POWER_RATIO`]
//! times our army, and a seat on a peaceful lane raids only with
//! `army-edge-raids-the-neighbour`'s edge. A Deity rival stands at three to
//! eight times our army and our seat plays Science, Religion, Culture or
//! Diplomacy, so the raid is unarmed there: it opened in none of 611 live
//! Deity games (`docs/OFFENSIVE_CAMPAIGN.md`) and in none of 200 simulated
//! ones (2026-12-26).
//!
//! What the Settler is worth was priced before this was written (draft
//! #10664, a pilot of 100 whole Deity games against `rhai-5-live` rivals on
//! one computer). A Settler handed to our seat on turn 20 won 56 games
//! against the baseline's 47 on the same maps (+9 points, standard error 6),
//! with 0.47 more cities at turn 60. Keeping the nearest rival from founding
//! anything on turns 15 to 60 did not: our seat held the same number of
//! cities and won no more. The Settler pays when it becomes OUR city.
//!
//! ## What it does
//!
//! When the stock raid finds nothing, the diplomacy pass asks
//! [`AdvancedAi::lone_settler_raid`]. It answers with a rival and its
//! Settler when all of this holds:
//!
//! - the stock raid's test of a Settler ([`AdvancedAi::raid_prizes_against`])
//!   less one line: in our sight, no foreign soldier on its tile or beside
//!   it, not in a city, a site of ours to found, a city of ours within
//!   [`super::RAID_SETTLER_HOME_RADIUS`] tiles. The stock test also asks
//!   that no Settler of our own is walking; this one does not, because the
//!   seat handed a second Settler on turn 20 founded with both;
//! - no soldier of that rival in our sight within [`LONE_SETTLER_CLEAR_TILES`]
//!   tiles of the Settler: the escort that is two steps behind retakes it;
//! - a soldier of ours walks onto the Settler this turn: the walk is played
//!   on a copy of the board as the declaration leaves it, with the moves the
//!   real turn then sends;
//! - the raid's standing rules: one war at a time, not before
//!   [`super::RAID_MIN_TURN`], not inside a stand-down, a declaration the
//!   game allows.
//!
//! The declaration, the bounded war and the peace offer are the raid's own
//! (`opportunistic_war.rs`). The capture is this rule's: the same diplomacy
//! pass that declares sends the soldier onto the Settler
//! ([`AdvancedAi::take_the_lone_settler`]), ahead of the unit loop, where a
//! soldier's post, healing and scouting all come before a capture.
//!
//! ## How the screen answers it
//!
//! `gene_screen`'s calibrated rivals used to take their war footing only for
//! wars they opened, so a simulated raid was answered from the rival's drawn
//! lane. `PacedSeat::answer_the_seats_wars` (`src/rival_war_pace.rs`) puts a
//! chair our seat declares on on the same footing.

use super::{RaidOpportunity, RaidPrize, RAID_MIN_TURN, RAID_SETTLER_HOME_RADIUS, SETTLER_PRIZE};
use crate::ai::advanced::AdvancedAi;
use crate::game::{Action, ActionFamilies, Game};
use crate::think;
use crate::Pos;

/// No soldier of the raided rival in our sight this close to the Settler.
pub(crate) const LONE_SETTLER_CLEAR_TILES: i32 = 3;
/// The most steps one turn's walk onto the Settler takes.
const LONE_SETTLER_WALK_STEPS: usize = 8;

impl AdvancedAi {
    /// Whether any rule of the raid family is on: the raid's bookkeeping, its
    /// walk onto a prize and its peace offer serve all three.
    pub(crate) fn raid_rules_on(&self) -> bool {
        self.opportunistic_war || self.opportunistic_war_2 || self.raid_takes_the_lone_settler
    }

    /// The rival whose unguarded Settler a soldier of ours takes this turn,
    /// with that Settler as the raid's one prize. See the module.
    #[cfg(test)]
    pub(crate) fn lone_settler_raid(&self, g: &Game, pid: usize) -> Option<RaidOpportunity> {
        self.lone_settler_plan(g, pid).map(|(raid, _)| raid)
    }

    /// [`Self::lone_settler_raid`] with the soldier that takes the Settler.
    pub(crate) fn lone_settler_plan(&self, g: &Game, pid: usize) -> Option<(RaidOpportunity, u32)> {
        if !self.lone_settler_rules_hold(g, pid) {
            return None;
        }
        // Nearest first; a city's only soldier leaves it last.
        let strikers = self.raid_strikers(g, pid);
        if strikers.is_empty() {
            return None;
        }
        let visible = self.battlefront_visibility(g, pid);
        let homes: Vec<Pos> = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| g.cities[&cid].pos)
            .collect();
        for target in self.lone_settler_targets(g, pid) {
            let prizes = self.lone_settlers_of(g, pid, target, &visible, &homes);
            if prizes.is_empty() {
                continue;
            }
            // Borders open with the war, and so does the Settler's tile: walk
            // it on the board as the declaration leaves it, with the moves
            // the real turn will send.
            let mut at_war = g.speculative_clone();
            if at_war
                .apply(pid, &Action::DeclareWar { player: target })
                .is_err()
            {
                continue;
            }
            for (_, goal) in prizes {
                let prize = RaidPrize::Settler {
                    pos: goal,
                    value: SETTLER_PRIZE,
                };
                let mut near: Vec<(bool, i32, u32)> = strikers
                    .iter()
                    .filter_map(|striker| {
                        let gap = g.wdist(striker.pos, goal);
                        let stride = (g.unit_max_moves(striker.uid).floor() as i32).max(1);
                        (gap <= stride).then_some((striker.lone_garrison, gap, striker.uid))
                    })
                    .collect();
                near.sort_unstable();
                for (_, _, uid) in near {
                    let mut walked = at_war.speculative_clone();
                    if Self::walks_onto(&mut walked, pid, uid, goal) {
                        let value = prize.value();
                        return Some((
                            RaidOpportunity {
                                target,
                                value,
                                prizes: vec![prize],
                            },
                            uid,
                        ));
                    }
                }
            }
        }
        None
    }

    /// The capture itself, in the diplomacy pass that declared the war and
    /// ahead of the unit loop. A soldier's own turn reaches a capture only
    /// after its post, its healing and its scouting (`units/military_turn.rs`),
    /// and a war declared for one Settler does not leave that Settler to the
    /// order of the unit loop.
    pub(crate) fn take_the_lone_settler(
        &self,
        g: &mut Game,
        pid: usize,
        striker: u32,
        raid: &RaidOpportunity,
    ) -> bool {
        let Some(goal) = raid.prizes.first().map(|prize| prize.pos()) else {
            return false;
        };
        if !g.is_at_war(pid, raid.target) {
            // The host has the declaration and has not answered: the raid's
            // own walk (`raid_prize_step`) follows when it does.
            return false;
        }
        let taken = Self::walks_onto(g, pid, striker, goal);
        let kind = g
            .units
            .get(&striker)
            .map_or("soldier", |unit| unit.kind.as_str());
        think!(self.journal(), Military, Decision,
               "{kind} {striker} takes the lone Settler of {}", g.players[raid.target].civ;
               "the war was declared for it this turn: {}",
               if taken { "taken" } else { "the walk was refused, the raid's pursuit follows" };
               goal);
        taken
    }

    /// Walk `uid` onto `goal` with this turn's movement. True when it stands
    /// there: at war, entering an enemy Settler's tile is the capture.
    fn walks_onto(g: &mut Game, pid: usize, uid: u32, goal: Pos) -> bool {
        // A soldier's turn is a few steps; the bound only ends a walk the
        // engine keeps accepting without progress.
        for _ in 0..LONE_SETTLER_WALK_STEPS {
            let Some(unit) = g.units.get(&uid) else {
                return false;
            };
            if unit.pos == goal {
                return true;
            }
            if unit.moves_left <= 0.0 {
                return false;
            }
            let next = if g.wdist(unit.pos, goal) == 1 {
                goal
            } else {
                match g.route_step(uid, goal, 0) {
                    Some(next) => next,
                    None => return false,
                }
            };
            if !g.can_move(uid, next)
                || g.apply(
                    pid,
                    &Action::Move {
                        unit: uid,
                        to: next,
                    },
                )
                .is_err()
            {
                return false;
            }
        }
        g.units.get(&uid).is_some_and(|unit| unit.pos == goal)
    }

    /// The raid's standing rules, and land of ours for the Settler.
    fn lone_settler_rules_hold(&self, g: &Game, pid: usize) -> bool {
        if !self.raid_takes_the_lone_settler
            || self.raid_war.is_some()
            || g.turn < g.standard_duration(RAID_MIN_TURN)
            || g.turn < self.peace_until
            || g.player_city_ids(pid).is_empty()
        {
            return false;
        }
        if g.players
            .iter()
            .any(|other| other.id != pid && other.is_major() && g.is_at_war(pid, other.id))
        {
            return false;
        }
        // A Settler is a prize when there is land of ours to put it on. One of
        // our own on the road does not unmake it: a seat handed a second
        // Settler on turn 20 founded with both (#10664).
        self.base.has_practical_settle_site(g, pid)
    }

    /// The majors the game lets us declare on now.
    fn lone_settler_targets(&self, g: &Game, pid: usize) -> Vec<usize> {
        g.legal_actions_within(pid, ActionFamilies::DIPLOMACY)
            .into_iter()
            .filter_map(|action| match action {
                Action::DeclareWar { player } => Some(player),
                _ => None,
            })
            .filter(|&target| {
                let rival = &g.players[target];
                rival.alive
                    && rival.is_major()
                    && g.has_met(pid, target)
                    && self.campaign_target_legal(g, pid, target)
            })
            .collect()
    }

    /// The pilot's census (#10664): the lone Settlers this seat sees at all
    /// while the standing rules hold, so the read can tell a rule short of
    /// chances from one short of reach. `lone_settler:seen` counts a Settler
    /// once (`lone_settler:seen_60` when first seen before turn 60) and
    /// `lone_settler:turns` once a turn it is seen. The keys are agent notes
    /// (`game::is_agent_note`), so a seat that plans on its own view keeps
    /// them.
    pub(crate) fn note_lone_settlers(&mut self, g: &mut Game, pid: usize) {
        if !self.lone_settler_rules_hold(g, pid) {
            return;
        }
        let visible = self.battlefront_visibility(g, pid);
        let homes: Vec<Pos> = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| g.cities[&cid].pos)
            .collect();
        let mut seen = Vec::new();
        for target in self.lone_settler_targets(g, pid) {
            seen.extend(
                self.lone_settlers_of(g, pid, target, &visible, &homes)
                    .into_iter()
                    .map(|(uid, _)| uid),
            );
        }
        let early = g.turn < g.standard_duration(60);
        for uid in seen {
            let first = self.lone_settlers_noted.insert(uid);
            for (key, counts) in [
                ("lone_settler:turns", true),
                ("lone_settler:seen", first),
                ("lone_settler:seen_60", first && early),
            ] {
                if counts {
                    *g.players[pid].counters.entry(key.to_string()).or_insert(0) += 1;
                }
            }
        }
    }

    /// The Settlers of `target` this rule may take: in our sight, outside a
    /// city, within [`RAID_SETTLER_HOME_RADIUS`] of a city of ours, with no
    /// other player's soldier on or beside them (the stock test) and none of
    /// `target`'s in our sight within [`LONE_SETTLER_CLEAR_TILES`].
    fn lone_settlers_of(
        &self,
        g: &Game,
        pid: usize,
        target: usize,
        visible: &crate::world::TileBits,
        homes: &[Pos],
    ) -> Vec<(u32, Pos)> {
        let soldier = |uid: &u32| {
            let unit = &g.units[uid];
            unit.owner != pid
                && !g.players[unit.owner].is_barbarian
                && g.rules.units[unit.kind].class == "military"
        };
        g.units
            .values()
            .filter(|unit| unit.owner == target && unit.kind.as_str() == "settler")
            .filter(|unit| {
                g.sees(visible, unit.pos)
                    && self.battlefront_unit_visible(g, pid, unit.id)
                    && g.city_at(unit.pos).is_none()
                    && homes
                        .iter()
                        .any(|home| g.wdist(*home, unit.pos) <= RAID_SETTLER_HOME_RADIUS)
            })
            .filter(|unit| {
                !g.wdisk(unit.pos, 1)
                    .into_iter()
                    .flat_map(|position| g.unit_ids_at(position))
                    .any(soldier)
            })
            .filter(|unit| {
                !g.units.values().any(|other| {
                    other.owner == target
                        && g.rules.units[other.kind].class == "military"
                        && g.wdist(other.pos, unit.pos) <= LONE_SETTLER_CLEAR_TILES
                        && g.sees(visible, other.pos)
                        && self.battlefront_unit_visible(g, pid, other.id)
                })
            })
            .map(|unit| (unit.id, unit.pos))
            .collect()
    }

    /// The declaration of a lone-Settler raid: a casus belli that is already
    /// legal, else the surprise war. It asks for no capture forecast
    /// (`declaration-needs-a-capture` prices a siege this war does not lay).
    pub(crate) fn lone_settler_opening(
        &self,
        g: &Game,
        pid: usize,
        target: usize,
    ) -> Option<Action> {
        if let Some(action) = self.preferred_war_opening_ungated(g, pid, target) {
            if matches!(action, Action::DeclareWarWithCasusBelli { .. }) {
                return Some(action);
            }
        }
        g.legal_actions_within(pid, ActionFamilies::DIPLOMACY)
            .into_iter()
            .find(|action| matches!(action, Action::DeclareWar { player } if *player == target))
    }
}

#[cfg(test)]
mod tests;
