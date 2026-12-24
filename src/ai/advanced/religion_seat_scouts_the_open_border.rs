//! `religion-seat-scouts-the-open-border`: an explorer of a founded Religion
//! seat charts the rival that lets it in before the rest of the map.
//!
//! **Why (444 real games, 2026-12-12..23, Online).** Once a rival whose cities
//! the seat knew too few of had granted passage, and the seat held a Scout, it
//! knew enough of them 20 turns later in 42% of 116 cases at turns 80-119,
//! against 20% without a grant. The grant lasts 30 turns, and the shipped goal
//! (`BasicAi::exploration_goal`) spends it on whichever fog in reach shows the
//! most tiles, the empty coast behind us as readily as the ground beside the
//! rival's cities.
//!
//! **What the gene does.** While `religion-seat-charts-the-rivals` acts for the
//! seat, a Scout of any era or a ship first aims at an unexplored tile it can
//! reach within [`CHARTING_RADIUS`] of a known city of a met rival that is
//! still under-charted ([`BasicAi::rival_is_under_charted`]), is at peace and
//! lets us through (`Game::has_open_borders`): the one that is nearest to the
//! unit and to that city together. With no such tile it explores as before.
//! Off, nothing changes.

use super::religion_seat_charts_the_rivals::CHARTING_RADIUS;
use super::AdvancedAi;
use crate::ai::BasicAi;
use crate::game::Game;
use crate::world::Pos;
use std::collections::BTreeMap;

/// Candidate tiles asked for a route before the unit explores as usual.
const OPEN_BORDER_ROUTE_TRIES: usize = 8;

impl AdvancedAi {
    /// Whether the explorers of this seat chart open rivals first this turn.
    pub(super) fn scouts_the_open_border(&self, g: &Game, pid: usize) -> bool {
        self.religion_seat_scouts_the_open_border
            && self.religion_seat_charts_the_rivals_active(g, pid)
    }
}

impl BasicAi {
    /// Where an explorer goes: the ground of a rival that lets it in, when the
    /// seat charts those first, and otherwise the shipped goal.
    pub(crate) fn explorer_goal(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        dry_only: bool,
    ) -> Option<Pos> {
        self.open_border_goal(g, pid, uid)
            .or_else(|| self.exploration_goal(g, pid, uid, dry_only))
    }

    fn open_border_goal(&self, g: &Game, pid: usize, uid: u32) -> Option<Pos> {
        if !self.scouts_the_open_border {
            return None;
        }
        let unit = g.units.get(&uid)?;
        let spec = &g.rules.units[unit.kind];
        let afloat = spec.domain.as_deref() == Some("sea");
        if spec.promotion_class != "recon" && !(afloat && spec.class == "military") {
            return None;
        }
        let seat = &g.players[pid];
        let origin = unit.pos;
        let dead = self.explore_dead.borrow();
        let retired = |position: &Pos| {
            dead.get(&uid)
                .and_then(|tiles| tiles.get(position))
                .is_some_and(|expiry| *expiry > g.turn)
        };
        let mut best: BTreeMap<Pos, i32> = BTreeMap::new();
        for rival in g.players.iter().filter(|rival| {
            rival.id != pid
                && rival.alive
                && !rival.is_minor
                && !rival.is_barbarian
                && !rival.is_free_city
                && !g.same_team(pid, rival.id)
                && g.has_met(pid, rival.id)
                && !g.is_at_war(pid, rival.id)
                && g.has_open_borders(pid, rival.id)
                && Self::rival_is_under_charted(g, pid, rival.id)
        }) {
            let mut anchors: Vec<Pos> = g.cities.with_ids_for_owner(rival.id, |cids| {
                cids.iter()
                    .map(|cid| g.cities[cid].pos)
                    .filter(|pos| seat.explored.contains(pos))
                    .collect()
            });
            anchors.extend(
                seat.remembered_cities
                    .values()
                    .filter(|city| city.owner == rival.id && !g.cities.contains_key(&city.id))
                    .map(|city| city.pos),
            );
            for anchor in anchors {
                for position in g.wdisk(anchor, CHARTING_RADIUS) {
                    let open = !seat.explored.contains(&position)
                        && !retired(&position)
                        && g.map.get(position).is_some_and(|tile| {
                            g.rules.is_passable(tile) && g.rules.is_water(tile) == afloat
                        });
                    if open {
                        let walk = g.wdist(origin, position) + g.wdist(anchor, position);
                        best.entry(position)
                            .and_modify(|held| *held = walk.min(*held))
                            .or_insert(walk);
                    }
                }
            }
        }
        let mut goals: Vec<(i32, Pos)> = best.into_iter().map(|(pos, walk)| (walk, pos)).collect();
        goals.sort_unstable();
        goals
            .into_iter()
            .take(OPEN_BORDER_ROUTE_TRIES)
            .map(|(_, position)| position)
            .find(|position| g.route_step(uid, *position, 0).is_some())
    }
}

#[cfg(test)]
mod tests;
