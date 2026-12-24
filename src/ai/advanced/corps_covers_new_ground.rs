//! A Religion seat's spreaders look for unseen rival cities the way a Scout
//! covers new ground (`ai/scouts_cover_new_ground.rs`).
//!
//! ## Why
//!
//! 111 live Religion-target games to 2026-12-23. At turn 125 the seat held 12
//! Apostles and 7 Missionaries with 70 unspent charges and 538 Faith, while 13
//! of the 23 rival cities it knew followed another faith; at turn 150, 86
//! charges and 687 Faith. An Apostle spent a charge on 4% of its turns and
//! walked on 80% of them, 31 tiles in ten turns for a net 16. On 29 of those
//! games replayed, 26% of the corps' turns went to charting a rival's ground,
//! 19% to seeking unseen cities and 10% to a Missionary's last-charge walk.
//! Each took one unexplored tile within nine of a known city, whatever it
//! would uncover.
//!
//! ## What it does
//!
//! The searching unit takes the fog with the best rate of tiles uncovered to
//! turns walked, a tile near a rival short of a charted majority counting
//! [`RIVAL_GROUND`] times, away from every other searcher's goal.
use super::*;

/// What fog near an under-charted rival's cities or borders counts, against
/// fog anywhere else.
const RIVAL_GROUND: f64 = 3.0;
/// How near a known city of such a rival its other cities stand.
const CITY_RING: i32 = 9;
/// How near ground of a rival its unseen city stands.
const BORDER_RING: i32 = 4;
/// How far apart two searchers' goals stay.
const SEARCHERS_APART: i32 = 5;

impl AdvancedAi {
    /// EXPERIMENT ONLY: what this step of a spreader's turn did.
    pub(super) fn corps_log(&self, g: &Game, pid: usize, uid: u32, what: &str, at: Option<Pos>) {
        if !g.is_handicap_exempt(pid) || std::env::var("CIVVIS_CORPS_LOG").is_err() {
            return;
        }
        let Some(unit) = g.units.get(&uid) else {
            eprintln!("CORPS t{} gone {uid} {what}", g.turn);
            return;
        };
        eprintln!(
            "CORPS t{} {} {uid} {what} at {},{} hp {} charges {} moves {:.1} site {:?} away {:?}",
            g.turn,
            unit.kind,
            unit.pos.0,
            unit.pos.1,
            unit.hp,
            unit.charges,
            unit.moves_left,
            at.and_then(|at| g.city_at(at)),
            at.map(|at| g.wdist(unit.pos, at))
        );
    }

    /// See the module. `held` is the goal this unit already walks to.
    pub(super) fn corps_new_ground(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        held: Option<Pos>,
        threats: &[BarbarianCaptureThreat],
    ) -> Option<Pos> {
        if BasicAi::scout_trial(g, pid, "CIVVIS_CORPS_GROUND", 0.0) <= 0.0 {
            return None;
        }
        let seat = &g.players[pid];
        let mut near = vec![false; g.map.tiles.len()];
        let mut mark = |centre: Pos, ring: i32| {
            g.map.for_each_disk(centre, ring, |pos| {
                if let Some(index) = g.map.tiles.index_of(pos) {
                    near[index] = true;
                }
            });
        };
        for rival in g.players.iter().filter(|rival| {
            rival.id != pid
                && rival.alive
                && !rival.is_minor
                && !rival.is_barbarian
                && !rival.is_free_city
                && !g.same_team(pid, rival.id)
                && g.has_met(pid, rival.id)
                && BasicAi::rival_is_under_charted(g, pid, rival.id)
        }) {
            for cid in g.player_city_ids(rival.id) {
                let pos = g.cities[&cid].pos;
                if seat.explored.contains(&pos) {
                    mark(pos, CITY_RING);
                }
            }
            for city in seat.remembered_cities.values() {
                if city.owner == rival.id && !g.cities.contains_key(&city.id) {
                    mark(city.pos, CITY_RING);
                }
            }
        }
        for border in &g.unseen_major_borders {
            mark(*border, BORDER_RING);
        }
        let mut taken: Vec<Pos> = Vec::new();
        let ours = |other: &u32| *other != uid && g.units.contains_key(other);
        taken.extend(
            self.charting_goals
                .borrow()
                .iter()
                .filter(|(other, _)| ours(other))
                .map(|(_, goal)| *goal),
        );
        taken.extend(
            self.rival_seekers
                .borrow()
                .iter()
                .filter(|(other, _)| ours(other))
                .map(|(_, (goal, _))| *goal),
        );
        let barred = |pos: Pos| {
            Self::religious_tile_in_reach(g, pid, pos, threats)
                || taken
                    .iter()
                    .any(|goal| g.wdist(*goal, pos) <= SEARCHERS_APART)
        };
        BasicAi::best_new_ground(g, pid, uid, held, true, &barred, &|fog, uncovers| {
            let weight = g
                .map
                .tiles
                .index_of(fog)
                .filter(|index| near[*index])
                .map_or(1.0, |_| RIVAL_GROUND);
            weight * uncovers as f64
        })
    }
}
