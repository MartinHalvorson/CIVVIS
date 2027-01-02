//! Experiment: warships take a city from the sea. They gather off the nearest
//! rival city their guns reach, declare once enough of them are there, shell
//! it together, and a melee ship or a soldier on the shore walks in.

use super::fist::fist_census;
use super::*;

/// The ships' one errand.
#[derive(Clone, Debug)]
pub(in crate::ai::advanced) struct Armada {
    pub(in crate::ai::advanced) city: u32,
    progress: u32,
    health: i32,
}

/// Steps from the city within which a ship counts as gathered.
const OFF_THE_COAST: i32 = 8;
/// Turns without a mark on the city before the ships try another.
const ARMADA_PATIENCE: u32 = 15;

fn sea(g: &Game, pos: Pos) -> bool {
    (g.map.get(pos)).is_some_and(|tile| g.rules.is_passable(tile) && g.rules.is_water(tile))
}

/// Water steps to the nearest tile of `from`, out to `reach`.
fn sails_to(g: &Game, from: impl Iterator<Item = Pos>, reach: i32) -> BTreeMap<Pos, i32> {
    let mut steps: BTreeMap<Pos, i32> = from.filter(|pos| sea(g, *pos)).map(|pos| (pos, 0)).collect();
    let mut queue: std::collections::VecDeque<Pos> = steps.keys().copied().collect();
    while let Some(pos) = queue.pop_front() {
        let here = steps[&pos];
        if here >= reach {
            continue;
        }
        for next in g.nbrs(pos) {
            if sea(g, next) && !steps.contains_key(&next) {
                steps.insert(next, here + 1);
                queue.push_back(next);
            }
        }
    }
    steps
}

impl AdvancedAi {
    fn warships(g: &Game, pid: usize, guns: bool) -> Vec<u32> {
        (g.player_unit_ids(pid).into_iter())
            .filter(|uid| {
                let unit = &g.units[uid];
                let spec = &g.rules.units[unit.kind];
                spec.domain.as_deref() == Some("sea") && spec.class == "military" && unit.hp >= 40
                    && (!guns || spec.has_ranged_attack())
            })
            .collect()
    }

    /// The rivals with a city that ships from our coast can shell.
    pub(in crate::ai::advanced) fn rivals_on_our_sea(&self, g: &Game, pid: usize) -> Vec<usize> {
        let ours: Vec<Pos> = (g.player_city_ids(pid).into_iter()).flat_map(|cid| g.wring(g.cities[&cid].pos, 1)).collect();
        let water = sails_to(g, ours.into_iter(), 40);
        let mut rivals: Vec<usize> = (g.cities.values())
            .filter(|city| city.owner != pid && g.players[city.owner].is_major() && g.players[pid].explored.contains(&city.pos))
            .filter(|city| g.wdisk(city.pos, 2).iter().any(|pos| water.contains_key(pos)))
            .map(|city| city.owner)
            .collect();
        rivals.sort_unstable();
        rivals.dedup();
        rivals
    }

    fn armada_aim(&self, g: &Game, pid: usize, guns: &[u32], not: Option<u32>) -> Option<u32> {
        let at_war = (0..g.players.len()).any(|id| id != pid && g.players[id].alive && g.players[id].is_major() && g.is_at_war(pid, id));
        let mut best: Option<(i32, u32)> = None;
        for city in g.cities.values() {
            let owner = city.owner;
            if owner == pid || Some(city.id) == not || !g.players[owner].is_major() || !g.players[pid].explored.contains(&city.pos) {
                continue;
            }
            if at_war && !g.is_at_war(pid, owner) || !self.campaign_target_legal(g, pid, owner) {
                continue;
            }
            let sails = sails_to(g, g.wdisk(city.pos, 2).into_iter(), 30);
            let mut out: Vec<i32> = guns.iter().filter_map(|uid| sails.get(&g.units[uid].pos).copied()).collect();
            if out.len() * 2 < guns.len() {
                continue;
            }
            out.sort_unstable();
            let posts = g.wdisk(city.pos, 2).into_iter().filter(|pos| sea(g, *pos)).count() as i32;
            let beach = g.wring(city.pos, 1).into_iter().any(|pos| sea(g, pos));
            let cost = out[out.len() / 2] + (g.city_strength(city.id) / 2.0) as i32 - posts.min(6)
                + if beach { 0 } else { 12 }
                - if city.is_capital { 4 } else { 0 };
            if best.is_none_or(|(least, _)| cost < least) {
                best = Some((cost, city.id));
            }
        }
        best.map(|(_, cid)| cid)
    }

    /// Whether the ships are taking a city of `rival` and can go on.
    pub(in crate::ai::advanced) fn the_armada_fights(&self, g: &Game, pid: usize, rival: usize) -> bool {
        self.armada.as_ref().and_then(|armada| g.cities.get(&armada.city)).is_some_and(|city| city.owner == rival)
            && Self::warships(g, pid, true).len() >= 3
            && g.military_power(pid) >= 0.7 * g.military_power(rival)
    }

    /// Runs at the start of the turn, after the army's own errand.
    pub(in crate::ai::advanced) fn lead_the_armada(&mut self, g: &mut Game, pid: usize) {
        let wanted = self.fleet_wanted(g);
        let guns = Self::warships(g, pid, true);
        if wanted == 0 || guns.len() < if self.armada.is_some() { 2 } else { wanted } {
            self.armada = None;
            return;
        }
        let mut left = None;
        if let Some(armada) = &mut self.armada {
            match g.cities.get(&armada.city).filter(|city| city.owner != pid) {
                Some(city) => {
                    let health = city.hp + city.wall_hp;
                    if health + 9 < armada.health || !g.is_at_war(pid, city.owner) && g.turn < armada.progress + 25 {
                        armada.health = health.min(armada.health);
                        if g.is_at_war(pid, city.owner) {
                            armada.progress = g.turn;
                        }
                    } else if g.turn > armada.progress + ARMADA_PATIENCE {
                        left = Some(armada.city);
                    }
                }
                None => left = Some(0),
            }
        }
        if left.is_some() {
            self.armada = None;
        }
        if self.armada.is_none() {
            let Some(city) = self.armada_aim(g, pid, &guns, left) else { return };
            let health = g.cities[&city].hp + g.cities[&city].wall_hp;
            self.armada = Some(Armada { city, progress: g.turn, health });
        }
        let cid = self.armada.as_ref().unwrap().city;
        let (at, owner) = (g.cities[&cid].pos, g.cities[&cid].owner);
        let sails = sails_to(g, g.wdisk(at, 2).into_iter(), 30);
        if !g.is_at_war(pid, owner) {
            let here = guns.iter().filter(|uid| sails.get(&g.units[uid].pos).is_some_and(|out| *out <= OFF_THE_COAST)).count();
            if here >= wanted.min(guns.len()) && g.military_power(pid) >= 0.7 * g.military_power(owner) {
                let war = (g.legal_actions_within(pid, crate::game::ActionFamilies::DIPLOMACY).into_iter())
                    .find(|action| matches!(action, Action::DeclareWar { player } if *player == owner));
                if let Some(war) = war {
                    let _ = g.apply(pid, &war);
                }
            }
        }
        let war = g.is_at_war(pid, owner);
        let mut ships = Self::warships(g, pid, false);
        let shoots = |g: &Game, uid: u32| g.units.get(&uid).is_some_and(|unit| g.rules.units[unit.kind].has_ranged_attack());
        ships.sort_by_key_shared(|uid| (!shoots(g, *uid), sails.get(&g.units[uid].pos).copied().unwrap_or(99), *uid));
        for uid in ships.clone() {
            if war {
                self.fist_strikes(g, pid, uid, cid, &ships);
            }
            let Some(city) = g.cities.get(&cid).filter(|city| city.owner != pid) else { return };
            // The melee ships keep back until the city can be taken.
            let goes_in = !shoots(g, uid) && war && city.hp <= 70 && city.wall_hp <= 0;
            let Some(unit) = g.units.get(&uid).filter(|unit| unit.moves_left > 0.0) else { continue };
            let now = sails.get(&unit.pos).copied().unwrap_or(99);
            let from = unit.pos;
            let best = (g.reachable(uid).into_iter())
                .filter_map(|pos| {
                    let out = *sails.get(&pos)?;
                    let far = g.wdist(pos, at);
                    if goes_in {
                        return (far < g.wdist(from, at)).then_some((far, out, pos));
                    }
                    (out < now).then_some((out, -far, pos))
                })
                .min();
            if let Some((_, _, dest)) = best {
                self.base.path_walk_to(g, pid, uid, dest);
            }
            if war && g.units.contains_key(&uid) {
                self.fist_strikes(g, pid, uid, cid, &ships);
            }
            // A ship cannot fortify: it gives up its moves, so that no later
            // order of this turn sails it away.
            if sails.get(&g.units.get(&uid).map_or(at, |unit| unit.pos)).is_some_and(|out| *out <= OFF_THE_COAST) {
                if let Some(unit) = g.units.get_mut(&uid) {
                    unit.moves_left = 0.0;
                }
            }
        }
        if fist_census() {
            let Some(city) = g.cities.get(&cid) else { return };
            let posted = Self::warships(g, pid, true).iter().filter(|uid| g.wdist(g.units[uid].pos, at) <= 2).count();
            eprintln!("ARMADA t{} p{pid} city{cid} war{war} guns{} posted{posted} hp{} w{} str{:.0} owner{}", g.turn, guns.len(), city.hp, city.wall_hp, g.city_strength(cid), city.owner);
        }
    }
}
