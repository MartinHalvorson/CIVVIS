//! SCRATCH: one early attack by the whole army, for a duel's Domination seat.
//! `CIVVIS_STRIKE=from:set_out:give_up:share`, e.g. `40:1.6:0.9:0.6`. From turn
//! `from`, while our military strength is at least `set_out` times the rival's,
//! every land soldier but one a city gathers at one place outside the rival's
//! borders near its capital. When `share` of the force stands there we declare,
//! and from then on it goes for the capital and does not turn back, until our
//! strength falls under `give_up` times the rival's.

use std::collections::{BTreeSet, HashSet};

use super::*;

/// Tiles from the gathering place that count as being there.
const GATHERED: i32 = 3;
/// Turns after which a force that half stands there goes with what it has.
const PATIENCE: u32 = 10;
/// A soldier under this health does not strike the city's walls or centre.
const STRIKE_HP: i32 = 35;

#[derive(Clone, Copy, Debug)]
struct Dial {
    from: u32,
    set_out: f64,
    give_up: f64,
    share: f64,
}

fn dial() -> Option<Dial> {
    static DIAL: std::sync::OnceLock<Option<Dial>> = std::sync::OnceLock::new();
    *DIAL.get_or_init(|| {
        let word = std::env::var("CIVVIS_STRIKE").ok()?;
        let part: Vec<f64> = word.split(':').filter_map(|p| p.parse().ok()).collect();
        Some(Dial {
            from: *part.first()? as u32,
            set_out: *part.get(1)?,
            give_up: *part.get(2)?,
            share: *part.get(3)?,
        })
    })
}

#[derive(Clone, Debug)]
pub(crate) struct Strike {
    rival: usize,
    target: u32,
    rally: Pos,
    centre: Pos,
    since: u32,
    half_since: Option<u32>,
    launched: bool,
}

fn soldier(g: &Game, uid: u32) -> bool {
    g.units.get(&uid).is_some_and(|unit| {
        let spec = &g.rules.units[unit.kind];
        spec.class == "military"
            && spec.promotion_class != "recon"
            && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
    })
}

fn ram(g: &Game, uid: u32) -> bool {
    g.units
        .get(&uid)
        .is_some_and(|unit| matches!(unit.kind.as_str(), "battering_ram" | "siege_tower"))
}

fn dry(g: &Game, pos: Pos) -> bool {
    g.map
        .get(pos)
        .is_some_and(|tile| !g.rules.is_water(tile) && g.rules.is_passable(tile))
        && g.city_at(pos).is_none()
}

fn owner_of(g: &Game, pos: Pos) -> Option<usize> {
    g.map
        .get(pos)
        .and_then(|tile| tile.owner_city)
        .and_then(|city| g.cities.get(&city))
        .map(|city| city.owner)
}

fn wall_of(g: &Game, pid: usize, cid: u32) -> i32 {
    let seen = g.players[pid].remembered_cities.get(&cid).map(|c| c.wall_hp);
    g.cities.get(&cid).map(|c| c.wall_hp).or(seen).unwrap_or(100)
}

/// No soldier of ours (other than `uid`) and no foreigner stands on `pos`.
fn free(g: &Game, pid: usize, uid: u32, pos: Pos) -> bool {
    g.unit_ids_at(pos).iter().all(|other| {
        *other == uid || (g.units[other].owner == pid && !(soldier(g, *other) && soldier(g, uid)))
    })
}

impl AdvancedAi {
    /// The strike is on or may come: no friendship with the rival.
    pub(super) fn duel_strike_plans(&self, g: &Game, pid: usize) -> bool {
        dial().is_some() && g.handicap_exempt.contains(&pid) && g.turn >= 5
    }

    /// The strike's war goes on: no peace.
    pub(super) fn duel_strike_presses(&self) -> bool {
        self.duel_strike.as_ref().is_some_and(|s| s.launched)
    }

    pub(super) fn run_duel_strike(&mut self, g: &mut Game, pid: usize) {
        let Some(dial) = dial() else { return };
        if !g.handicap_exempt.contains(&pid) || g.turn < dial.from || g.winner.is_some() {
            return;
        }
        let rivals: Vec<usize> = g
            .players
            .iter()
            .filter(|p| p.id != pid && p.alive && p.is_major())
            .map(|p| p.id)
            .collect();
        let [rival] = rivals[..] else {
            if g.turn.is_multiple_of(5) {
                eprintln!("STRIKEWAIT {} t={} rivals {}", g.seed, g.turn, rivals.len());
            }
            return;
        };
        let target = g
            .cities
            .values()
            .find(|c| c.is_capital && c.original_owner == rival)
            .map(|c| (c.id, c.pos, c.owner))
            .or_else(|| {
                g.players[pid]
                    .remembered_cities
                    .values()
                    .find(|c| c.is_capital && c.original_owner == rival)
                    .map(|c| (c.id, c.pos, c.owner))
            });
        if g.turn.is_multiple_of(5) {
            let known: BTreeSet<u32> = g
                .cities
                .values()
                .filter(|c| c.owner == rival)
                .map(|c| c.id)
                .chain(
                    g.players[pid]
                        .remembered_cities
                        .values()
                        .filter(|c| c.owner == rival)
                        .map(|c| c.id),
                )
                .collect();
            eprintln!(
                "STRIKESEE {} v {} t={} cities {} capital {} met {} war {} open {}",
                g.players[pid].civ,
                g.players[rival].civ,
                g.turn,
                known.len(),
                target.is_some(),
                g.has_met(pid, rival),
                g.is_at_war(pid, rival),
                g.has_open_borders(pid, rival)
            );
        }
        let Some((target, centre, owner)) = target else {
            return;
        };
        if owner == pid {
            self.duel_strike = None;
            return;
        }
        let say = self.duel_strike.is_none() && g.turn % 5 == 0;
        if !g.has_met(pid, rival) || !g.players[pid].explored.contains(&centre) {
            if say {
                eprintln!("STRIKEWAIT {} t={} capital unseen, met {}", g.seed, g.turn, g.has_met(pid, rival));
            }
            return;
        }
        let (ours, theirs) = (g.military_power(pid), g.military_power(rival).max(1.0));
        let need = if self.duel_strike.is_some() {
            dial.give_up
        } else {
            dial.set_out
        };
        if ours < need * theirs {
            if say {
                eprintln!("STRIKEWAIT {} t={} weak {ours:.0} v {theirs:.0}", g.seed, g.turn);
            }
            if self.duel_strike.take().is_some() {
                eprintln!("STRIKE {} t={} gives up {ours:.0} v {theirs:.0}", g.seed, g.turn);
            }
            return;
        }
        let force = self.duel_strike_force(g, pid);
        let bodies = force.iter().filter(|uid| soldier(g, **uid)).count();
        if bodies < 6 {
            if say {
                eprintln!("STRIKEWAIT {} t={} bodies {bodies}", g.seed, g.turn);
            }
            return;
        }
        if self
            .duel_strike
            .as_ref()
            .is_none_or(|s| s.target != target || s.rival != rival)
        {
            let Some(rally) = self.duel_strike_rally(g, pid, rival, centre, &force) else {
                if say {
                    eprintln!("STRIKEWAIT {} t={} no rally, {bodies} soldiers", g.seed, g.turn);
                }
                return;
            };
            eprintln!(
                "STRIKE {} t={} sets out: {bodies} soldiers {ours:.0} v {theirs:.0}, rally {rally:?} {} tiles from the capital",
                g.seed,
                g.turn,
                g.wdist(rally, centre)
            );
            self.duel_strike = Some(Strike {
                rival,
                target,
                rally,
                centre,
                since: g.turn,
                half_since: None,
                launched: false,
            });
        }
        let mut strike = self.duel_strike.clone().expect("set above");
        if !strike.launched {
            let there: Vec<u32> = force
                .iter()
                .copied()
                .filter(|uid| g.wdist(g.units[uid].pos, strike.rally) <= GATHERED + 1)
                .collect();
            let weight = |list: &[u32]| {
                list.iter()
                    .filter(|uid| soldier(g, **uid))
                    .map(|uid| Game::unit_military_strength(&g.rules.units[g.units[uid].kind]))
                    .sum::<f64>()
            };
            let (near, all) = (weight(&there), weight(&force).max(1.0));
            let walls = wall_of(g, pid, target) > 0;
            let opener = !walls
                || there.iter().any(|uid| ram(g, *uid))
                || there
                    .iter()
                    .filter(|uid| g.rules.units[g.units[*uid].kind].siege)
                    .count()
                    >= 2;
            if near >= 0.5 * all && strike.half_since.is_none() {
                strike.half_since = Some(g.turn);
            }
            let waited = strike
                .half_since
                .is_some_and(|since| g.turn - since >= PATIENCE);
            if (near >= dial.share * all && opener && near >= theirs) || waited {
                if !g.is_at_war(pid, rival) {
                    if let Some(open) = self.edge_rush_opening(g, pid, rival) {
                        let _ = g.apply(pid, &open);
                    }
                }
                if g.is_at_war(pid, rival) {
                    strike.launched = true;
                    eprintln!(
                        "STRIKE {} t={} goes: {near:.0} of {all:.0} there after {} turns, v {theirs:.0}, walls {} opener {opener}",
                        g.seed,
                        g.turn,
                        g.turn - strike.since,
                        wall_of(g, pid, target)
                    );
                }
            }
        }
        self.duel_strike = Some(strike.clone());
        if strike.launched {
            self.duel_strike_assault(g, pid, &strike, &force);
        } else {
            self.duel_strike_gather(g, pid, &strike, &force);
        }
    }

    /// Every land soldier and ram but the soldier that keeps each city.
    fn duel_strike_force(&self, g: &Game, pid: usize) -> Vec<u32> {
        let mut force: BTreeSet<u32> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| (soldier(g, *uid) || ram(g, *uid)) && !g.is_embarked(&g.units[uid]))
            .collect();
        for cid in g.player_city_ids(pid) {
            let home = g.cities[&cid].pos;
            let keeper = force
                .iter()
                .copied()
                .filter(|uid| soldier(g, *uid) && g.wdist(g.units[uid].pos, home) <= 4)
                .min_by(|a, b| {
                    let key = |uid: &u32| {
                        let unit = &g.units[uid];
                        (
                            g.wdist(unit.pos, home) > 0,
                            Game::unit_military_strength(&g.rules.units[unit.kind]) as i64,
                            g.wdist(unit.pos, home),
                            *uid,
                        )
                    };
                    key(a).cmp(&key(b))
                });
            if let Some(keeper) = keeper {
                force.remove(&keeper);
            }
        }
        force.into_iter().collect()
    }

    /// The gathering place: dry land outside the rival's borders, 4 to 10
    /// tiles from its capital, with room for the force, that one of it reaches.
    fn duel_strike_rally(
        &self,
        g: &Game,
        pid: usize,
        rival: usize,
        centre: Pos,
        force: &[u32],
    ) -> Option<Pos> {
        let homes: Vec<Pos> = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| g.cities[&cid].pos)
            .collect();
        let open = |pos: Pos| dry(g, pos) && owner_of(g, pos).is_none_or(|owner| owner == pid);
        let guns: Vec<Pos> = g
            .cities
            .values()
            .filter(|city| city.owner == rival)
            .map(|city| city.pos)
            .collect();
        let mut places: Vec<(i32, Pos)> = g
            .wdisk(centre, 10)
            .into_iter()
            .filter(|pos| g.wdist(*pos, centre) >= 4 && open(*pos))
            .filter(|pos| guns.iter().all(|gun| g.wdist(*gun, *pos) >= 3))
            .filter(|pos| g.wdisk(*pos, 2).into_iter().filter(|t| open(*t)).count() >= 10)
            .filter_map(|pos| {
                let home = homes.iter().map(|home| g.wdist(*home, pos)).min()?;
                Some((3 * g.wdist(pos, centre) + home, pos))
            })
            .collect();
        places.sort_unstable();
        let lead = *force
            .iter()
            .filter(|uid| soldier(g, **uid))
            .min_by_key(|uid| (g.wdist(g.units[uid].pos, centre), **uid))?;
        places
            .into_iter()
            .take(24)
            .map(|(_, pos)| pos)
            .find(|pos| {
                g.units[&lead].pos == *pos
                    || g.route_step_to_any(lead, &HashSet::from([*pos])).is_some()
            })
    }

    fn duel_strike_walk(&mut self, g: &mut Game, pid: usize, uid: u32, goals: &HashSet<Pos>) {
        for _ in 0..4 {
            let Some(unit) = g.units.get(&uid) else { return };
            if unit.moves_left <= 0.0 || goals.contains(&unit.pos) || goals.is_empty() {
                return;
            }
            let here = unit.pos;
            let Some(next) = g.route_step_to_any(uid, goals) else {
                return;
            };
            let far = self
                .march_destination(g, uid, goals, next, |_, _, _| true)
                .is_some_and(|to| g.apply(pid, &Action::MoveTo { unit: uid, to }).is_ok());
            if !far
                && g.apply(
                    pid,
                    &Action::Move {
                        unit: uid,
                        to: next,
                    },
                )
                .is_err()
            {
                return;
            }
            if g.units.get(&uid).is_none_or(|unit| unit.pos == here) {
                return;
            }
        }
    }

    fn duel_strike_gather(&mut self, g: &mut Game, pid: usize, strike: &Strike, force: &[u32]) {
        let mut order = force.to_vec();
        order.sort_by_key(|uid| (g.wdist(g.units[uid].pos, strike.rally), *uid));
        for uid in order {
            self.duel_strike_shoot(g, pid, uid, None);
            let stand = |pos: Pos| {
                dry(g, pos) && owner_of(g, pos) != Some(strike.rival) && free(g, pid, uid, pos)
            };
            let mut goals = HashSet::new();
            for reach in 0..=GATHERED + 1 {
                goals.extend(g.wdisk(strike.rally, reach).into_iter().filter(|p| stand(*p)));
                if goals.len() >= 3 {
                    break;
                }
            }
            self.duel_strike_walk(g, pid, uid, &goals);
            self.duel_strike_shoot(g, pid, uid, None);
            self.duel_strike_swing(g, pid, uid, 60);
            let _ = g.apply(pid, &Action::Fortify { unit: uid });
        }
    }

    /// A shot at the weakest enemy soldier in range, else at `city`.
    fn duel_strike_shoot(&self, g: &mut Game, pid: usize, uid: u32, city: Option<Pos>) -> bool {
        let Some(unit) = g.units.get(&uid) else {
            return false;
        };
        let spec = &g.rules.units[unit.kind];
        if unit.moves_left <= 0.0 || !spec.has_ranged_attack() {
            return false;
        }
        let (here, range, siege) = (unit.pos, spec.range.max(1), spec.siege);
        let sight = g.player_vision_frame(pid);
        let mut marks: Vec<(i32, i32, Pos)> = g
            .units
            .values()
            .filter(|foe| {
                foe.owner != pid
                    && g.is_at_war(pid, foe.owner)
                    && g.wdist(here, foe.pos) <= range
                    && g.sees(&sight, foe.pos)
                    && g.city_at(foe.pos).is_none()
                    && g.rules.units[foe.kind].class == "military"
            })
            .map(|foe| (foe.hp, g.wdist(here, foe.pos), foe.pos))
            .collect();
        marks.sort_unstable();
        let mut targets: Vec<Pos> = marks.into_iter().map(|(_, _, pos)| pos).collect();
        if let Some(pos) = city.filter(|pos| g.wdist(here, *pos) <= range) {
            if siege {
                targets.insert(0, pos);
            } else {
                targets.push(pos);
            }
        }
        targets
            .into_iter()
            .any(|target| g.apply(pid, &Action::Ranged { unit: uid, target }).is_ok())
    }

    /// A blow at the weakest enemy soldier beside `uid` that does it more harm
    /// than it takes.
    fn duel_strike_swing(&self, g: &mut Game, pid: usize, uid: u32, min_hp: i32) -> bool {
        let Some(unit) = g.units.get(&uid) else {
            return false;
        };
        let spec = &g.rules.units[unit.kind];
        if unit.moves_left <= 0.0 || unit.hp < min_hp || spec.has_ranged_attack() || !soldier(g, uid)
        {
            return false;
        }
        let (here, power) = (unit.pos, spec.strength);
        let foe = g
            .wring(here, 1)
            .into_iter()
            .filter(|tile| g.city_at(*tile).is_none())
            .flat_map(|tile| g.unit_ids_at(tile).to_vec())
            .filter_map(|other| g.units.get(&other))
            .filter(|other| {
                other.owner != pid
                    && g.is_at_war(pid, other.owner)
                    && g.rules.units[other.kind].class == "military"
                    && (g.rules.units[other.kind].strength <= power + 6.0 || other.hp <= 40)
            })
            .map(|other| (other.hp, other.pos))
            .min();
        foe.is_some_and(|(_, target)| g.apply(pid, &Action::Attack { unit: uid, target }).is_ok())
    }

    fn duel_strike_assault(&mut self, g: &mut Game, pid: usize, strike: &Strike, force: &[u32]) {
        let cid = strike.target;
        let centre = strike.centre;
        let held = |g: &Game| g.winner.is_none() && g.cities.get(&cid).is_none_or(|c| c.owner != pid);
        let state = |g: &Game| g.cities.get(&cid).map_or((200, 999), |c| (c.hp, c.wall_hp));
        let ((hp0, walls0), turn) = (state(g), g.turn);
        let near = |g: &Game, uid: &u32| g.units.get(uid).map_or(99, |u| g.wdist(u.pos, centre));
        let mut shooters: Vec<u32> = Vec::new();
        let mut takers: Vec<u32> = Vec::new();
        let mut rams: Vec<u32> = Vec::new();
        for &uid in force {
            if ram(g, uid) {
                rams.push(uid);
            } else if g.rules.units[g.units[&uid].kind].has_ranged_attack() {
                shooters.push(uid);
            } else {
                takers.push(uid);
            }
        }
        for list in [&mut shooters, &mut takers, &mut rams] {
            list.sort_by_key(|uid| (near(g, uid), *uid));
        }
        let mut blows = 0;
        // The shooters first: at what bars the way, then at the city.
        for &uid in &shooters {
            if !held(g) {
                return;
            }
            if self.duel_strike_shoot(g, pid, uid, Some(centre)) {
                blows += 1;
                continue;
            }
            let range = g
                .units
                .get(&uid)
                .map_or(1, |u| g.rules.units[u.kind].range.max(1));
            let goals: HashSet<Pos> = g
                .wdisk(centre, range)
                .into_iter()
                .filter(|p| g.wdist(*p, centre) >= range.min(2) && dry(g, *p) && free(g, pid, uid, *p))
                .collect();
            self.duel_strike_walk(g, pid, uid, &goals);
            if self.duel_strike_shoot(g, pid, uid, Some(centre)) {
                blows += 1;
            }
        }
        // A ram rides to the city's edge, on a tile of ours when one stands there.
        for &uid in &rams {
            let edge = |own: bool| -> HashSet<Pos> {
                g.wring(centre, 1)
                    .into_iter()
                    .filter(|p| dry(g, *p) && free(g, pid, uid, *p))
                    .filter(|p| !own || g.unit_ids_at(*p).iter().any(|o| soldier(g, *o)))
                    .collect()
            };
            let goals = if edge(true).is_empty() { edge(false) } else { edge(true) };
            self.duel_strike_walk(g, pid, uid, &goals);
        }
        let opened = |g: &Game| {
            state(g).1 <= 20
                || rams.iter().any(|uid| {
                    g.units.get(uid).is_some_and(|u| {
                        g.wdist(u.pos, centre) <= 1
                            && g.city_allows_siege_support(cid, u.kind.as_str())
                    })
                })
        };
        for pass in 0..2 {
            for &uid in &takers {
                if !held(g) {
                    return;
                }
                let Some(unit) = g.units.get(&uid) else {
                    continue;
                };
                if unit.moves_left <= 0.0 {
                    continue;
                }
                if g.wdist(unit.pos, centre) > 1 {
                    if self.duel_strike_swing(g, pid, uid, 60) {
                        blows += 1;
                        continue;
                    }
                    let goals: HashSet<Pos> = g
                        .wring(centre, 1)
                        .into_iter()
                        .filter(|p| dry(g, *p) && free(g, pid, uid, *p))
                        .collect();
                    let goals = if goals.is_empty() {
                        g.wdisk(centre, 2)
                            .into_iter()
                            .filter(|p| dry(g, *p) && free(g, pid, uid, *p))
                            .collect()
                    } else {
                        goals
                    };
                    self.duel_strike_walk(g, pid, uid, &goals);
                }
                let Some(unit) = g.units.get(&uid) else {
                    continue;
                };
                let last = state(g).0 <= 40;
                if unit.moves_left > 0.0
                    && g.wdist(unit.pos, centre) == 1
                    && (unit.hp >= STRIKE_HP || last)
                    && opened(g)
                    && g.apply(
                        pid,
                        &Action::Attack {
                            unit: uid,
                            target: centre,
                        },
                    )
                    .is_ok()
                {
                    blows += 1;
                    continue;
                }
                if pass == 1 && self.duel_strike_swing(g, pid, uid, 50) {
                    blows += 1;
                }
            }
        }
        for &uid in force {
            let _ = g.apply(pid, &Action::Fortify { unit: uid });
        }
        let ring = force.iter().filter(|uid| near(g, uid) <= 2).count();
        let (hp1, walls1) = state(g);
        eprintln!(
            "STRIKE {} t={turn} at the capital: {ring} of {} within 2, blows {blows}, city {hp0}/{walls0} -> {}/{}{}",
            g.seed,
            force.len(),
            hp1,
            walls1,
            if held(g) { "" } else { " TAKEN" }
        );
    }
}
