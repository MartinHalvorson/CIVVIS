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
//!
//! Arm 258 looks harder. In Game 11 the seat led all five civilizations it knew on turn 88
//! and had 22 spreaders in the western half of the map; three civilizations it had not met
//! stood in the east, and nobody was sent there. Six targets, up to one spreader in three,
//! the founder's Scouts as well, and every unit whose search would take it more than
//! [`NEAR`] tiles goes to a gap instead.

use super::*;

const LOOK: i32 = 8;
const EMPTY: i32 = 6;
const APART: i32 = 8;
const TARGETS: usize = 3;
const MORE_TARGETS: usize = 6;
const NEAR: i32 = 8;
/// Rows at either pole that hold no city.
const POLAR: i32 = 3;

impl AdvancedAi {
    pub(super) fn x_gap_search(&self, g: &Game) -> bool {
        matches!(g.max_turns, 256 | 258) && self.plays_planning_rules()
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
        if g.max_turns == 258 {
            return unseen.max(MORE_TARGETS.min(corps / 3));
        }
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
                let most = if g.max_turns == 258 { MORE_TARGETS } else { TARGETS };
                if targets.len() == most {
                    break;
                }
            }
        }
        targets
    }

    /// Arm 258: whether a search whose goal is `goal` gives way to a gap.
    pub(super) fn x_far_search(&self, g: &Game, uid: u32, goal: Option<Pos>) -> bool {
        g.max_turns == 258 && goal.is_none_or(|goal| g.wdist(g.units[&uid].pos, goal) > NEAR)
    }

    /// Arm 258: a founder's Scout goes to the gap nearest it while a civilization is unseen.
    pub(in crate::ai) fn x_scout_gap(g: &Game, pid: usize, uid: u32) -> Option<Pos> {
        let founder = &g.players[pid];
        let scouts = g.max_turns == 258
            && founder.religion.is_some()
            && g.handicap_exempt.contains(&pid)
            && g.rules.units[g.units[&uid].kind].promotion_class == "recon";
        if !scouts {
            return None;
        }
        let hidden = g.players.iter().any(|rival| {
            rival.id != pid
                && rival.alive
                && rival.is_major()
                && !BasicAi::contact_fleet_city_known(g, pid, rival.id)
        });
        if !hidden {
            return None;
        }
        let origin = g.units[&uid].pos;
        let mut targets = Self::x_gap_targets(g, pid);
        targets.sort_by_key(|&target| (g.wdist(origin, target), target));
        targets.into_iter().find_map(|target| {
            let mut fog: Vec<(i32, Pos)> = g
                .wdisk(target, 5)
                .into_iter()
                .filter(|p| !founder.explored.contains(p) && g.unit_can_traverse(uid, *p))
                .map(|p| (g.wdist(target, p), p))
                .collect();
            fog.sort_unstable();
            let near = fog.into_iter().map(|(_, p)| p).take(8);
            near.into_iter().find(|&p| g.route_step(uid, p, 0).is_some())
        })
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
