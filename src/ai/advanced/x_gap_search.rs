//! EXPERIMENT, never merged, arm 256 (`--turns 256`): the Religion seat's seekers look for
//! an unseen civilization where one can be, not in the fog nearest them.
//!
//! In Game 10 of Series 5 the seat met the ninth civilization on turn 100, saw its first
//! city on turn 129 and converted one on turn 147, with 90 to 116 unspent charges in hand:
//! one seeker, and the wandering surplus, took the nearest fog in the west, and the
//! civilization stood in the north-east.
//!
//! A target is a land tile at the edge of the known world with much fog within
//! [`LOOK`] tiles that is at least [`EMPTY`] tiles from every known city. Everything comes
//! from the seat's own map. Over eight filmed games at turns 90 and 105 one of three such
//! targets stood within eight tiles of an unseen civilization on seven boards of eight.

use super::*;

const LOOK: i32 = 8;
const EMPTY: i32 = 6;
const APART: i32 = 8;
const TARGETS: usize = 3;
/// Rows at either pole that hold no city.
const POLAR: i32 = 3;

impl AdvancedAi {
    pub(super) fn x_gap_search(&self, g: &Game) -> bool {
        g.max_turns == 256 && self.plays_planning_rules()
    }

    /// Seekers for civilizations with no city on our map: one each, and in the arm up to
    /// three for as long as one is unseen or unmet, at most one in four of the corps.
    pub(super) fn x_unseen_seekers(&self, g: &Game, pid: usize) -> usize {
        let unseen = Self::unseen_met_rivals(g, pid);
        if !self.x_gap_search(g) {
            return unseen;
        }
        let unmet = g.players.iter().any(|rival| {
            rival.id != pid && rival.alive && rival.is_major() && !g.has_met(pid, rival.id)
        });
        if unseen == 0 && !unmet {
            return 0;
        }
        let corps = g
            .units
            .values()
            .filter(|unit| unit.owner == pid && unit.charges > 0)
            .filter(|unit| matches!(unit.kind.as_str(), "missionary" | "apostle"))
            .count();
        unseen.max(TARGETS.min(corps / 4))
    }

    /// The widest gaps in what this seat knows, the widest first.
    fn x_gap_targets(g: &Game, pid: usize) -> Vec<Pos> {
        let seat = &g.players[pid];
        let explored = &seat.explored;
        let mut known: BTreeSet<Pos> = g
            .cities
            .values()
            .filter(|city| city.owner == pid || explored.contains(&city.pos))
            .map(|city| city.pos)
            .collect();
        known.extend(seat.remembered_cities.values().map(|city| city.pos));
        let near: BTreeSet<Pos> = known
            .iter()
            .flat_map(|&city| g.wdisk(city, EMPTY - 1))
            .collect();
        let fog = |p: &Pos| {
            p.1 >= POLAR && p.1 < g.map.height - POLAR && !explored.contains(p)
        };
        let mut edge: Vec<(std::cmp::Reverse<usize>, Pos)> = explored
            .to_btree()
            .into_iter()
            .filter(|p| {
                g.map
                    .get(*p)
                    .is_some_and(|tile| g.rules.is_passable(tile) && !g.rules.is_water(tile))
            })
            .filter(|p| g.wdisk(*p, 2).iter().any(&fog))
            .map(|p| {
                let empty = g.wdisk(p, LOOK);
                let empty = empty.iter().filter(|q| fog(q) && !near.contains(q));
                (std::cmp::Reverse(empty.count()), p)
            })
            .filter(|(empty, _)| empty.0 > 0)
            .collect();
        edge.sort_unstable();
        let mut targets: Vec<Pos> = Vec::new();
        for (_, p) in edge {
            if targets.iter().all(|&other| g.wdist(other, p) > APART) {
                targets.push(p);
                if targets.len() == TARGETS {
                    break;
                }
            }
        }
        targets
    }

    /// The fog that `uid` walks to: beside the nearest gap that no other seeker has taken.
    pub(super) fn x_gap_goal(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        alone: bool,
        open: impl Fn(Pos) -> bool,
    ) -> Option<Pos> {
        if !self.x_gap_search(g) {
            return None;
        }
        let origin = g.units[&uid].pos;
        let taken: Vec<Pos> = if alone {
            let seekers = self.rival_seekers.borrow();
            let others = seekers.iter().filter(|(other, _)| **other != uid);
            others.map(|(_, (goal, _))| *goal).collect()
        } else {
            Vec::new()
        };
        let mut targets = Self::x_gap_targets(g, pid);
        targets.sort_by_key(|&target| {
            let met = taken.iter().any(|&goal| g.wdist(goal, target) <= APART);
            (met, g.wdist(origin, target), target)
        });
        targets.into_iter().find_map(|target| {
            let mut fog: Vec<(i32, Pos)> = g
                .wdisk(target, 5)
                .into_iter()
                .filter(|p| !g.players[pid].explored.contains(p))
                .map(|p| (g.wdist(target, p), p))
                .collect();
            fog.sort_unstable();
            fog.into_iter().map(|(_, p)| p).take(12).find(|&p| open(p))
        })
    }
}
