//! Experiment: the army as one fist. It gathers at one rally outside the
//! victim's borders, declares once enough of it stands there, and goes in
//! together: no soldier walks ahead of the body, shots fall on the soldiers
//! before the city, and the melee take an open city.

use super::*;

/// The army's one errand.
#[derive(Clone, Debug)]
pub(in crate::ai::advanced) struct Fist {
    city: u32,
    rally: Pos,
    /// The turn this city was named, or the war reached it.
    named: u32,
    /// The turn the war last got somewhere, and the city's health then.
    progress: u32,
    health: i32,
    /// The assault is on: everyone goes to the wall.
    storming: bool,
}

/// What the fist is told by `CIVVIS_X_FIRST`.
#[derive(Clone, Copy, Debug)]
pub(in crate::ai::advanced) struct FistTerms {
    /// Soldiers at the rally before the declaration; 0 turns the fist off.
    pub(in crate::ai::advanced) bodies: usize,
    /// Their strength over what stands at the city.
    pub(in crate::ai::advanced) local: f64,
    /// Whether it declares without the Formal War.
    pub(in crate::ai::advanced) surprise: bool,
    /// Turns of war without progress before it lets go.
    pub(in crate::ai::advanced) patience: u32,
    /// Bombers from which it also leads any war already on; 0 turns that off.
    pub(in crate::ai::advanced) wing: usize,
    /// Whether the melee go for the wall itself once it can be broken,
    /// past the defenders in the field.
    pub(in crate::ai::advanced) storm: bool,
    /// Whether a soldier at war only ever steps nearer the city, by a walk
    /// that reads its own side's soldiers as passable.
    pub(in crate::ai::advanced) column: bool,
    /// Melee that must be able to arrive together before the army leaves its
    /// ring three tiles out and storms the wall; 0 turns the assault off.
    pub(in crate::ai::advanced) assault: usize,
}

pub(super) fn fist_census() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("CIVVIS_X_FIST").is_some())
}

/// A soldier under this health leaves the fist to heal.
const FIST_HEALS_UNDER: i32 = 40;
/// How far from the city the fist's orders reach at war.
const FIST_FIELD: i32 = 9;
/// Tiles from the rally that count as gathered.
const GATHERED: i32 = 3;

fn land_soldier(g: &Game, uid: u32) -> bool {
    let unit = &g.units[&uid];
    let spec = &g.rules.units[unit.kind];
    spec.class == "military"
        && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
        && (spec.is_melee_capable() || spec.has_ranged_attack())
        && spec.promotion_class != "recon"
        && !g.is_embarked(unit)
}

fn breaker(g: &Game, uid: u32) -> bool {
    matches!(g.units[&uid].kind.as_str(), "battering_ram" | "siege_tower")
}

fn dry(g: &Game, pos: Pos) -> bool {
    (g.map.get(pos)).is_some_and(|tile| g.rules.is_passable(tile) && !g.rules.is_water(tile))
}

/// Whether ours may stand on `pos` at peace.
fn stand(g: &Game, pid: usize, pos: Pos) -> bool {
    dry(g, pos)
        && g.city_at(pos).is_none()
        && (g.map.get(pos))
            .and_then(|tile| tile.owner_city)
            .and_then(|city| g.cities.get(&city))
            .is_none_or(|city| city.owner == pid || g.has_open_borders(pid, city.owner))
}

/// What the walk to `city` costs from each land tile within `reach` of it,
/// whoever stands on the way.
fn walks_to(g: &Game, city: Pos, reach: i32) -> BTreeMap<Pos, f64> {
    let mut cost = BTreeMap::from([(city, 0.0)]);
    let mut queue = std::collections::BTreeSet::from([(0_i64, city)]);
    while let Some((_, pos)) = queue.pop_first() {
        let here = cost[&pos];
        for next in g.nbrs(pos) {
            if !dry(g, next) || g.wdist(next, city) > reach {
                continue;
            }
            let walk = here + g.step_cost(next, pos).clamp(0.5, 3.0);
            if cost.get(&next).is_none_or(|least| walk + 1e-9 < *least) {
                cost.insert(next, walk);
                queue.insert(((walk * 1000.0) as i64, next));
            }
        }
    }
    cost
}

/// Land steps from `from` out to `reach`, over any border.
fn steps_from(g: &Game, from: Pos, reach: i32) -> BTreeMap<Pos, i32> {
    let mut steps = BTreeMap::from([(from, 0)]);
    let mut queue = std::collections::VecDeque::from([from]);
    while let Some(pos) = queue.pop_front() {
        let here = steps[&pos];
        if here >= reach {
            continue;
        }
        for next in g.nbrs(pos) {
            if dry(g, next) && !steps.contains_key(&next) {
                steps.insert(next, here + 1);
                queue.push_back(next);
            }
        }
    }
    steps
}

/// What a blow of `uid` takes off the walls and off the city, on average.
fn blow(g: &Game, pid: usize, uid: u32, city: &CityView) -> (f64, f64) {
    let spec = &g.rules.units[g.units[&uid].kind];
    let standing = city.wall_fraction();
    if spec.has_ranged_attack() {
        let half = wall_damage_per_shot_reading(g, uid, city.id, false);
        let whole = if spec.siege { half } else { half * 2.0 };
        return (half.min(f64::from(city.wall_hp)), whole * (1.0 - standing));
    }
    let Some((att, def)) = g.city_melee_exchange_strengths(uid, city.id) else {
        return (0.0, 0.0);
    };
    let whole = g.expected_city_damage(att, def);
    let (ram, tower) = g.siege_support_effects(pid, city.id, city.pos, &spec.promotion_class);
    let share = if ram { 1.0 } else { 0.15 };
    let through = if tower { whole } else { whole * (1.0 - standing) };
    ((whole * share).min(f64::from(city.wall_hp)), through)
}

impl AdvancedAi {
    /// The city the fist is at, for the plan.
    pub(in crate::ai::advanced) fn fist_objective(&self) -> Option<u32> {
        self.fist.as_ref().map(|fist| fist.city)
    }

    /// The soldiers it has: all but the nearest one to the capital.
    fn fist_members(&self, g: &Game, pid: usize) -> Vec<u32> {
        let mut members: Vec<u32> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| land_soldier(g, *uid) || breaker(g, *uid))
            .filter(|uid| !self.guard_is_reserved_for_civilian(*uid))
            .collect();
        // Who stands at a city of ours with an enemy at hand defends it.
        let attacked: Vec<Pos> = (g.player_city_ids(pid).into_iter())
            .map(|cid| g.cities[&cid].pos)
            .filter(|pos| !hostiles_near(g, pid, *pos, 4).is_empty())
            .collect();
        let objective = self.fist_objective().and_then(|cid| g.cities.get(&cid)).map(|city| city.pos);
        members.retain(|uid| {
            let here = g.units[uid].pos;
            objective.is_some_and(|at| g.wdist(at, here) <= 5) || attacked.iter().all(|pos| g.wdist(*pos, here) > 2)
        });
        let capital = (g.player_city_ids(pid).into_iter())
            .map(|cid| &g.cities[&cid])
            .max_by_key(|city| (city.is_capital, std::cmp::Reverse(city.id)))
            .map(|city| city.pos);
        if let Some(home) = capital {
            let guard = (members.iter().copied())
                .filter(|uid| land_soldier(g, *uid))
                .min_by_key(|uid| (g.wdist(g.units[uid].pos, home), *uid));
            members.retain(|uid| Some(*uid) != guard);
        }
        // A city just taken keeps one soldier while an enemy is near it.
        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            if city.captured_from.is_none() || hostiles_near(g, pid, city.pos, 4).is_empty() {
                continue;
            }
            let stays = (members.iter().copied())
                .filter(|uid| land_soldier(g, *uid) && g.wdist(g.units[uid].pos, city.pos) <= 2)
                .min_by_key(|uid| (g.wdist(g.units[uid].pos, city.pos), g.units[uid].hp, *uid));
            members.retain(|uid| Some(*uid) != stays);
        }
        members
    }

    /// The middle of the army: the member nearest all the others.
    fn fist_middle(g: &Game, members: &[u32]) -> Option<Pos> {
        members
            .iter()
            .map(|uid| g.units[uid].pos)
            .min_by_key(|pos| {
                let far: i32 = members.iter().map(|uid| g.wdist(g.units[uid].pos, *pos)).sum();
                (far, *pos)
            })
    }

    /// The city to take first and the rally before it.
    fn fist_aim(&self, g: &Game, pid: usize, rival: usize, members: &[u32], not: Option<u32>) -> Option<(u32, Pos)> {
        let middle = Self::fist_middle(g, members)?;
        let best_melee = (members.iter())
            .filter(|uid| g.rules.units[g.units[uid].kind].is_melee_capable())
            .map(|uid| g.unit_strength(&g.units[uid], false))
            .fold(0.0, f64::max);
        let explored = &g.players[pid].explored;
        let wing = self.fist_terms(g).is_some_and(|terms| terms.wing > 0 && Self::fist_wing(g, pid).len() >= terms.wing);
        let mut best: Option<(f64, u32, Pos)> = None;
        for cid in g.player_city_ids(rival) {
            let city = &g.cities[&cid];
            if Some(cid) == not || !explored.contains(&city.pos) {
                continue;
            }
            let steps = steps_from(g, city.pos, 24);
            let Some(walk) = steps.get(&middle).copied() else { continue };
            let room = |pos: Pos| g.wdisk(pos, 2).into_iter().filter(|near| stand(g, pid, *near)).count();
            let rally = (steps.iter())
                .filter(|(pos, out)| (3..=9).contains(*out) && stand(g, pid, **pos))
                .map(|(pos, out)| {
                    let short = members.len().min(10).saturating_sub(room(*pos)) as f64;
                    let cost = 2.0 * f64::from(*out) + 0.5 * f64::from(g.wdist(*pos, middle)) + 1.5 * short;
                    (cost, *pos)
                })
                .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            let Some((_, rally)) = rally else { continue };
            let cost = f64::from(walk)
                + (g.city_strength(cid) - best_melee).max(-15.0) / 2.0
                + if city.wall_hp > 0 { 6.0 } else { 0.0 }
                - if city.is_capital { 3.0 } else { 0.0 }
                + if wing && !Self::air_surge_in_range(g, pid, city.pos) { 40.0 } else { 0.0 };
            if best.is_none_or(|(least, _, _)| cost < least) {
                best = Some((cost, cid, rally));
            }
        }
        best.map(|(_, cid, rally)| (cid, rally))
    }

    /// The Bombers that stand ready.
    pub(in crate::ai::advanced) fn fist_wing(g: &Game, pid: usize) -> Vec<u32> {
        (g.player_unit_ids(pid).into_iter())
            .filter(|uid| Self::air_surge_is_bomber(g, g.units[uid].kind) && g.units[uid].hp >= 50)
            .collect()
    }

    /// The rival to fight with the wing: the one the army is already at, or
    /// the enemy whose city in the Bombers' range costs the army least.
    fn wing_war(&self, g: &Game, pid: usize, terms: &FistTerms) -> Option<usize> {
        if terms.wing == 0 || Self::fist_wing(g, pid).len() < terms.wing {
            return None;
        }
        let enemies: Vec<usize> = (0..g.players.len())
            .filter(|&id| id != pid && g.players[id].alive && g.players[id].is_major() && g.is_at_war(pid, id))
            .collect();
        let fought = (self.fist.as_ref())
            .and_then(|fist| g.cities.get(&fist.city))
            .map(|city| city.owner)
            .filter(|owner| enemies.contains(owner));
        fought.or_else(|| {
            let members = self.fist_members(g, pid);
            let middle = Self::fist_middle(g, &members)?;
            (enemies.into_iter())
                .filter_map(|rival| {
                    let (city, _) = self.fist_aim(g, pid, rival, &members, None)?;
                    let city = &g.cities[&city];
                    Self::air_surge_in_range(g, pid, city.pos).then(|| (g.wdist(middle, city.pos), rival))
                })
                .min()
                .map(|(_, rival)| rival)
        })
    }

    /// The Bombers open the city the army stands before, then hit its defenders.
    fn fist_bombs(&mut self, g: &mut Game, pid: usize, cid: u32) {
        for uid in Self::fist_wing(g, pid) {
            let Some(city) = g.cities.get(&cid).filter(|city| city.owner != pid) else { return };
            let at = city.pos;
            let open = city.wall_hp <= 0 && city.hp <= 1;
            let mut marks: Vec<Pos> = if open { Vec::new() } else { vec![at] };
            let mut foes: Vec<(i32, i32, Pos)> = (hostiles_near(g, pid, at, 2).into_iter())
                .filter_map(|pos| strongest_hostile_at(g, pid, pos).map(|foe| (g.wdist(pos, at), g.units[&foe].hp, pos)))
                .filter(|(out, _, _)| *out > 0)
                .collect();
            foes.sort_unstable();
            marks.extend(foes.into_iter().map(|(_, _, pos)| pos));
            for target in marks {
                if g.apply(pid, &Action::AirStrike { unit: uid, target }).is_ok() {
                    break;
                }
            }
        }
    }

    /// Runs at the start of the turn, before any other order.
    pub(in crate::ai::advanced) fn lead_the_fist(&mut self, g: &mut Game, pid: usize) {
        let marching = self.fist_terms(g).and_then(|terms| {
            let rival = self.victim_to_march_on(g, pid);
            rival.or_else(|| self.wing_war(g, pid, &terms)).map(|rival| (terms, rival))
        });
        let Some((terms, rival)) = marching else {
            self.fist = None;
            return;
        };
        let members = self.fist_members(g, pid);
        let at_war = g.is_at_war(pid, rival);
        let mut left = None;
        if let Some(fist) = &mut self.fist {
            let standing = g.cities.get(&fist.city).filter(|city| city.owner == rival);
            match standing {
                Some(city) if at_war => {
                    if city.hp + 9 < fist.health {
                        (fist.health, fist.progress) = (city.hp, g.turn);
                    }
                    if g.turn - fist.progress > terms.patience {
                        left = Some(fist.city);
                    }
                }
                // Walls went up before the army was there: look again.
                Some(city) if city.wall_hp > 0 && g.turn > fist.named + 3 => left = Some(0),
                Some(_) if !stand(g, pid, fist.rally) => left = Some(0),
                Some(_) => {}
                None => left = Some(0),
            }
        }
        if left.is_some() {
            self.fist = None;
        }
        if self.fist.is_none() {
            let Some((city, rally)) = self.fist_aim(g, pid, rival, &members, left) else {
                return;
            };
            think!(self.journal(), Military, Strategy,
                   "The army goes for {}", g.cities[&city].name;
                   "fist: {} soldiers gather at {rally:?}, {} tiles from it", members.len(),
                   g.wdist(rally, g.cities[&city].pos);
                   g.cities[&city].pos);
            self.fist = Some(Fist { city, rally, named: g.turn, progress: g.turn, health: 200, storming: false });
        }
        let fist = self.fist.clone().unwrap();
        if !at_war {
            self.fist_gathers(g, pid, rival, &fist, &terms, &members);
        }
        if g.is_at_war(pid, rival) {
            self.fist_fights(g, pid, &fist, &members);
        }
    }

    fn fist_gathers(&mut self, g: &mut Game, pid: usize, rival: usize, fist: &Fist, terms: &FistTerms, members: &[u32]) {
        let at = g.cities[&fist.city].pos;
        let gathered: Vec<u32> = (members.iter().copied())
            .filter(|uid| g.wdist(g.units[uid].pos, fist.rally) <= GATHERED)
            .filter(|uid| land_soldier(g, *uid) && g.units[uid].hp >= 70)
            .collect();
        let melee = (gathered.iter())
            .filter(|uid| g.rules.units[g.units[uid].kind].is_melee_capable())
            .count();
        let breaks = g.cities[&fist.city].wall_hp <= 0
            || self.the_wing_opens(g, pid, at)
            || (members.iter()).any(|uid| {
                g.wdist(g.units[uid].pos, fist.rally) <= GATHERED
                    && (breaker(g, *uid) || arm_of(g, *uid) == Arm::Siege)
            });
        let ratio = self.local_strength_ratio(g, pid, &gathered, &[rival], at);
        let soldiers = members.iter().filter(|uid| land_soldier(g, **uid)).count();
        let waited = g.turn - fist.named >= 10;
        let ready = gathered.len() >= terms.bodies
            && melee >= 2
            && breaks
            && ratio >= terms.local
            && (waited || gathered.len() * 5 >= soldiers * 3);
        think!(self.journal(), Military, Detail,
               "The army gathers for {}", g.cities[&fist.city].name;
               "fist: {} of {soldiers} at {:?}, {melee} melee, {ratio:.2} times what stands there, breaks the walls {breaks}",
               gathered.len(), fist.rally; at);
        if ready {
            let opening = self.preferred_war_opening_ungated(g, pid, rival);
            let declares = |action: &Action| matches!(action, Action::DeclareWar { .. } | Action::DeclareWarWithCasusBelli { .. });
            let opening = match opening {
                Some(action) if declares(&action) => Some(action),
                other if terms.surprise => (g.legal_actions_within(pid, crate::game::ActionFamilies::DIPLOMACY).into_iter())
                    .find(|action| matches!(action, Action::DeclareWar { player } if *player == rival))
                    .or(other),
                other => other,
            };
            if let Some(action) = opening {
                let war = declares(&action);
                if g.apply(pid, &action).is_ok() && war {
                    think!(self.journal(), Military, Strategy,
                           "The army falls on {}", g.cities[&fist.city].name;
                           "fist: {} soldiers from {:?}, {ratio:.2} times what stands there", gathered.len(), fist.rally; at);
                    if let Some(fist) = &mut self.fist {
                        (fist.progress, fist.health) = (g.turn, g.cities[&fist.city].hp);
                    }
                    return;
                }
            }
        }
        let mut marchers = members.to_vec();
        marchers.sort_by_key_shared(|uid| (g.wdist(g.units[uid].pos, fist.rally), *uid));
        for uid in marchers {
            let here = g.units[&uid].pos;
            if g.units[&uid].moves_left <= 0.0 || g.wdist(here, fist.rally) > 25 {
                continue;
            }
            if g.wdist(here, fist.rally) > 2 {
                let goals: FastSet<Pos> = (g.wdisk(fist.rally, 2).into_iter())
                    .filter(|pos| stand(g, pid, *pos) && g.unit_ids_at(*pos).is_empty())
                    .collect();
                self.fist_walks(g, pid, uid, &goals, Some(rival));
            }
            if g.units.get(&uid).is_some_and(|unit| unit.moves_left > 0.0) {
                let _ = g.apply(pid, &Action::Fortify { unit: uid });
            }
        }
    }

    /// Walk `uid` toward `goals` with every move it has.
    fn fist_walks(&mut self, g: &mut Game, pid: usize, uid: u32, goals: &FastSet<Pos>, avoid: Option<usize>) -> bool {
        let mut walked = false;
        for _ in 0..4 {
            let Some(unit) = g.units.get(&uid) else { break };
            if unit.moves_left <= 0.0 || goals.contains(&unit.pos) {
                break;
            }
            let Some(next) = g.route_step_to_any(uid, goals) else { break };
            let ours = |g: &Game, pos: Pos| {
                (g.map.get(pos)).and_then(|tile| tile.owner_city).and_then(|city| g.cities.get(&city)).map(|city| city.owner)
            };
            let clear = |g: &Game, _: Pos, path: &[Pos]| avoid.is_none_or(|rival| path.iter().all(|pos| ours(g, *pos) != Some(rival)));
            let whole = self.march_destination(g, uid, goals, next, clear);
            let went = match whole {
                Some(dest) => self.base.path_walk_to(g, pid, uid, dest),
                None => g.can_move(uid, next)
                    && avoid.is_none_or(|rival| ours(g, next) != Some(rival))
                    && g.apply(pid, &Action::Move { unit: uid, to: next }).is_ok(),
            };
            if !went {
                break;
            }
            walked = true;
        }
        walked
    }

    fn fist_fights(&mut self, g: &mut Game, pid: usize, fist: &Fist, members: &[u32]) {
        let at = g.cities[&fist.city].pos;
        let mut force: Vec<u32> = (members.iter().copied())
            .filter(|uid| land_soldier(g, *uid) && g.units[uid].hp >= FIST_HEALS_UNDER)
            .filter(|uid| g.wdist(g.units[uid].pos, at) <= FIST_FIELD)
            .collect();
        // The rest comes up to the rally first.
        let mut coming: Vec<u32> = (members.iter().copied())
            .filter(|uid| breaker(g, *uid) || g.units[uid].hp >= FIST_HEALS_UNDER)
            .filter(|uid| (FIST_FIELD + 1..=25).contains(&g.wdist(g.units[uid].pos, at)))
            .collect();
        coming.sort_by_key_shared(|uid| (g.wdist(g.units[uid].pos, at), *uid));
        for uid in coming {
            let goals: FastSet<Pos> = (g.wdisk(fist.rally, 3).into_iter())
                .filter(|pos| dry(g, *pos) && g.unit_ids_at(*pos).is_empty())
                .collect();
            self.fist_walks(g, pid, uid, &goals, None);
        }
        if force.is_empty() {
            return;
        }
        let shoots = |g: &Game, uid: u32| g.rules.units[g.units[&uid].kind].has_ranged_attack();
        // The body: nobody goes nearer than two tiles ahead of the soldier
        // who makes it three fifths of the force.
        let mut out: Vec<i32> = force.iter().map(|uid| g.wdist(g.units[uid].pos, at)).collect();
        out.sort_unstable();
        let body = out[(out.len() * 3).div_ceil(5) - 1];
        let near = out.iter().filter(|tiles| **tiles <= 5).count();
        let city = &g.cities[&fist.city];
        let rams = (members.iter().copied())
            .filter(|uid| breaker(g, *uid) && breach_support_works(g, *uid, fist.city))
            .collect::<Vec<u32>>();
        let wing = self.fist_terms(g).is_some_and(|terms| terms.wing > 0 && Self::fist_wing(g, pid).len() >= terms.wing)
            && Self::air_surge_in_range(g, pid, at);
        let opens = city.wall_hp <= 0
            || wing
            || rams.iter().any(|uid| g.wdist(g.units[uid].pos, at) <= 5)
            || force.iter().any(|uid| arm_of(g, *uid) == Arm::Siege && g.wdist(g.units[uid].pos, at) <= 4);
        let front = match () {
            () if !opens => 3,
            () if body <= 4 && (near >= 3 || !wing) || near >= 4 && near * 5 >= out.len() * 2 => 1,
            () => (body - 2).max(3),
        };
        // The Bombers wait for a soldier who can walk in this turn.
        let walks_in = |uid: &u32| {
            let unit = &g.units[uid];
            let spec = &g.rules.units[unit.kind];
            spec.is_melee_capable() && !spec.has_ranged_attack() && f64::from(g.wdist(unit.pos, at)) <= unit.moves_left.max(1.0)
        };
        if wing && front == 1 && force.iter().any(walks_in) {
            self.fist_bombs(g, pid, fist.city);
        }
        let walks = walks_to(g, at, FIST_FIELD + 4);
        let wanted = self.fist_terms(g).map_or(0, |terms| terms.assault);
        let mut front = front;
        if wanted > 0 {
            let close = |tiles: f64| {
                (force.iter())
                    .filter(|uid| !shoots(g, **uid) && g.units[uid].hp >= 50)
                    .filter(|uid| walks.get(&g.units[uid].pos).is_some_and(|walk| *walk <= tiles))
                    .count()
            };
            let slots = (g.wring(at, 1).into_iter())
                .filter(|pos| dry(g, *pos) && hostiles_near(g, pid, *pos, 0).is_empty())
                .count();
            let broken = g.cities[&fist.city].wall_hp <= 0 || rams.iter().any(|uid| g.wdist(g.units[uid].pos, at) <= 4);
            let was = self.fist.as_ref().is_some_and(|fist| fist.storming);
            let storming = broken && if was { close(5.0) >= 2 } else { close(4.5) >= wanted.min(slots).max(2) };
            if let Some(fist) = &mut self.fist {
                fist.storming = storming;
            }
            front = if storming { 1 } else { 3 };
            if storming {
                self.fist_storms(g, pid, fist, &mut force, &rams, &walks);
            }
        }
        for ram in &rams {
            self.fist_ram(g, pid, *ram, at, &force);
        }
        let dawn: Vec<(u32, i32)> = force.iter().map(|uid| (*uid, g.wdist(g.units[uid].pos, at))).collect();
        if fist_census() {
            self.fist_counts(g, pid, fist, &force, &rams, front, opens, body);
        }
        force.sort_by_key_shared(|uid| (!shoots(g, *uid), g.wdist(g.units[uid].pos, at), *uid));
        for uid in &force {
            self.fist_strikes(g, pid, *uid, fist.city, &force);
        }
        force.sort_by_key_shared(|uid| {
            g.units.get(uid).map_or((true, 99, *uid), |unit| (shoots(g, *uid), g.wdist(unit.pos, at), *uid))
        });
        // The wall is down, or a ram that breaks it stands with the melee.
        let storms = self.fist_terms(g).is_some_and(|terms| terms.storm)
            && front == 1
            && (g.cities[&fist.city].wall_hp <= 0 || rams.iter().any(|uid| g.units.get(uid).is_some_and(|ram| g.wdist(ram.pos, at) <= 4)));
        let column = self.fist_terms(g).is_some_and(|terms| terms.column).then(|| walks_to(g, at, FIST_FIELD + 4));
        if let Some(walks) = &column {
            // From the front backwards, so that each leaves room for the next.
            force.sort_by_key_shared(|uid| {
                let walk = g.units.get(uid).and_then(|unit| walks.get(&unit.pos)).copied().unwrap_or(99.0);
                ((walk * 1000.0) as i64, *uid)
            });
        }
        for pass in 0..2 {
            for uid in force.clone() {
                let Some(unit) = g.units.get(&uid) else { continue };
                let foot = pass == 0 && front == 1 && fist_census() && !g.rules.units[unit.kind].has_ranged_attack();
                let was = unit.pos;
                if unit.moves_left <= 0.0 || unit.attacks_left <= 0 {
                    if foot {
                        eprintln!("FISTWHY {} d{}", if unit.attacks_left <= 0 { "struck" } else { "spent" }, g.wdist(was, at));
                    }
                    continue;
                }
                if g.cities.get(&fist.city).is_none_or(|city| city.owner == pid) {
                    return;
                }
                if self.fist_strikes(g, pid, uid, fist.city, &force) {
                    continue;
                }
                if let Some(walks) = &column {
                    self.fist_closes(g, pid, uid, at, front, walks);
                    if g.units.contains_key(&uid) {
                        self.fist_strikes(g, pid, uid, fist.city, &force);
                    }
                    if pass == 1 && g.units.get(&uid).is_some_and(|unit| unit.moves_left > 0.0) {
                        let _ = g.apply(pid, &Action::Fortify { unit: uid });
                    }
                    continue;
                }
                let goals = self.fist_stands(g, pid, uid, at, front, storms);
                if foot && goals.contains(&was) {
                    eprintln!("FISTWHY atgoal d{}", g.wdist(was, at));
                }
                if !goals.contains(&g.units[&uid].pos) {
                    self.fist_walks(g, pid, uid, &goals, None);
                    if foot {
                        let now = g.units.get(&uid).map_or(was, |unit| unit.pos);
                        let why = match () {
                            () if now != was => "walked",
                            () if g.route_step_to_any(uid, &goals).is_none() => "noroute",
                            () => "stuck",
                        };
                        let step = g.route_step_to_any(uid, &goals);
                        let tile = |pos: Pos| g.map.get(pos).map(|tile| format!("{}/{}{}", tile.terrain, tile.feature.map_or(String::new(), |name| name.to_string()), if tile.hills { "/hill" } else { "" }));
                        eprintln!(
                            "FISTWHY {why} d{} t{} u{uid} {} {was:?}>{now:?} left{:.1} next {step:?} {:?} goals{} near{}",
                            g.wdist(was, at), g.turn, g.units.get(&uid).map_or("dead".to_string(), |unit| unit.kind.to_string()),
                            g.units.get(&uid).map_or(0.0, |unit| unit.moves_left), step.and_then(tile), goals.len(),
                            goals.iter().map(|goal| g.wdist(*goal, was)).min().unwrap_or(99),
                        );
                    }
                    if g.units.contains_key(&uid) {
                        self.fist_strikes(g, pid, uid, fist.city, &force);
                    }
                }
                if pass == 1 && g.units.get(&uid).is_some_and(|unit| unit.moves_left > 0.0) {
                    let _ = g.apply(pid, &Action::Fortify { unit: uid });
                }
            }
            for ram in &rams {
                self.fist_ram(g, pid, *ram, at, &force);
            }
        }
        if fist_census() {
            let moved: Vec<String> = (dawn.iter())
                .filter(|(uid, _)| !g.units.get(uid).is_some_and(|unit| g.rules.units[unit.kind].has_ranged_attack()))
                .map(|(uid, was)| match g.units.get(uid) {
                    Some(unit) => format!("{was}>{}{}", g.wdist(unit.pos, at), if unit.attacks_left <= 0 { "x" } else { "" }),
                    None => format!("{was}>dead"),
                })
                .collect();
            eprintln!("FISTEND t{} p{pid} city{} {}", g.turn, fist.city, moved.join(" "));
        }
        self.fist_heals(g, pid, members, at);
        self.force_groups_dirty = true;
    }

    /// The assault: all close up, the rams join the melee at the wall, the
    /// shooters go first, and whoever stands at the wall strikes the city.
    fn fist_storms(&mut self, g: &mut Game, pid: usize, fist: &Fist, force: &mut Vec<u32>, rams: &[u32], walks: &BTreeMap<Pos, f64>) {
        let at = g.cities[&fist.city].pos;
        let shoots = |g: &Game, uid: &u32| g.units.get(uid).is_some_and(|unit| g.rules.units[unit.kind].has_ranged_attack());
        force.sort_by_key_shared(|uid| {
            let walk = g.units.get(uid).and_then(|unit| walks.get(&unit.pos)).copied().unwrap_or(99.0);
            (shoots(g, uid), (walk * 1000.0) as i64, *uid)
        });
        let (shooters, melee): (Vec<u32>, Vec<u32>) = force.iter().copied().partition(|uid| shoots(g, uid));
        // Shooters already in range clear the tiles at the wall before the melee walk.
        for uid in shooters.clone() {
            self.fist_strikes(g, pid, uid, fist.city, force);
        }
        for uid in force.clone() {
            self.fist_closes(g, pid, uid, at, 1, walks);
        }
        for ram in rams {
            self.fist_ram(g, pid, *ram, at, force);
        }
        for uid in shooters.clone() {
            self.fist_strikes(g, pid, uid, fist.city, force);
        }
        for uid in melee {
            if g.cities.get(&fist.city).is_none_or(|city| city.owner == pid) {
                return;
            }
            self.fist_strikes(g, pid, uid, fist.city, force);
        }
        force.retain(|uid| g.units.contains_key(uid));
    }

    /// Step to the free tile within this turn's reach that is nearest the city
    /// by the walk, or stay: never away from it, so nobody circles his own side.
    fn fist_closes(&mut self, g: &mut Game, pid: usize, uid: u32, at: Pos, front: i32, walks: &BTreeMap<Pos, f64>) {
        let Some(unit) = g.units.get(&uid) else { return };
        let here = unit.pos;
        let shoots = g.rules.units[unit.kind].has_ranged_attack();
        let reach = g.unit_attack_range(uid).max(1);
        if unit.moves_left <= 0.0 || shoots && front == 1 && g.wdist(here, at) <= reach {
            return;
        }
        // The wall is for the melee.
        let nearest = if shoots { front.max(2) } else { front };
        let now = walks.get(&here).copied().unwrap_or(f64::MAX);
        let best = (g.reachable(uid).into_iter())
            .filter(|pos| *pos != here && dry(g, *pos) && g.city_at(*pos).is_none() && g.wdist(*pos, at) >= nearest)
            .filter_map(|pos| Some((*walks.get(&pos)?, pos)))
            .filter(|(walk, _)| walk + 1e-9 < now)
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        if let Some((_, dest)) = best {
            self.base.path_walk_to(g, pid, uid, dest);
        }
    }

    /// One line a turn of war: what keeps the melee from the wall.
    #[allow(clippy::too_many_arguments)]
    fn fist_counts(&self, g: &Game, pid: usize, fist: &Fist, force: &[u32], rams: &[u32], front: i32, opens: bool, body: i32) {
        let at = g.cities[&fist.city].pos;
        let Some(city) = CityView::of(g, fist.city) else { return };
        let ring = g.wring(at, 1);
        let dry_ring = ring.iter().filter(|pos| dry(g, **pos)).count();
        let held = ring.iter().filter(|pos| !hostiles_near(g, pid, **pos, 0).is_empty()).count();
        let melee: Vec<u32> = (force.iter().copied())
            .filter(|uid| !g.rules.units[g.units[uid].kind].has_ranged_attack())
            .collect();
        let (mut lethal, mut open, mut routed, mut blocked) = (0, 0, 0, 0);
        for uid in &melee {
            let tiles: Vec<Pos> = (ring.iter().copied())
                .filter(|pos| dry(g, *pos) && g.unit_ids_at(*pos).iter().all(|other| {
                    g.units[other].owner == pid && g.rules.units[g.units[other].kind].class != "military"
                }))
                .collect();
            let (bad, good): (Vec<Pos>, Vec<Pos>) = tiles.into_iter().partition(|pos| self.step_is_lethal(g, pid, *uid, *pos));
            lethal += bad.len();
            open += good.len();
            let goals: FastSet<Pos> = good.into_iter().collect();
            if !goals.is_empty() {
                if g.route_step_to_any(*uid, &goals).is_some() { routed += 1 } else { blocked += 1 }
            }
        }
        let blows = |ring: i32| -> f64 {
            (force.iter()).filter(|uid| g.wdist(g.units[uid].pos, at) <= ring)
                .map(|uid| { let (walls, health) = blow(g, pid, *uid, &city); walls + health }).sum()
        };
        let each = (melee.iter())
            .filter_map(|uid| {
                let (att, def) = g.city_melee_exchange_strengths(*uid, fist.city)?;
                let (walls, health) = blow(g, pid, *uid, &city);
                Some((walls + health, g.expected_damage(def, att)))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap_or((0.0, 0.0));
        eprintln!(
            "FIST t{} p{pid} city{} hp{} w{} force{} melee{} front{front} opens{opens} body{body} ramsok{} ramd{} ringdry{dry_ring} ringheld{held} lethal{lethal} open{open} routed{routed} blocked{blocked} blows{:.0} need{} best{:.0} taken{:.0}",
            g.turn, fist.city, city.hp, city.wall_hp, force.len(), melee.len(), rams.len(),
            rams.iter().filter_map(|uid| g.units.get(uid)).map(|unit| g.wdist(unit.pos, at)).min().unwrap_or(99),
            blows(3), (city.hp + city.wall_hp) / 3, each.0, each.1,
        );
    }

    /// A ram or tower goes with the soldier nearest the city.
    fn fist_ram(&mut self, g: &mut Game, pid: usize, ram: u32, at: Pos, force: &[u32]) {
        let Some(unit) = g.units.get(&ram) else { return };
        if unit.moves_left <= 0.0 {
            return;
        }
        let lead = (force.iter())
            .filter_map(|uid| g.units.get(uid))
            .filter(|unit| g.rules.units[unit.kind].is_melee_capable() && !g.rules.units[unit.kind].has_ranged_attack())
            .min_by_key(|unit| (g.wdist(unit.pos, at), -unit.hp, unit.id))
            .map(|unit| unit.pos);
        let Some(lead) = lead else { return };
        if g.wdist(g.units[&ram].pos, at) <= 1 && !g.unit_ids_at(g.units[&ram].pos).iter().all(|id| *id == ram) {
            return;
        }
        if g.units[&ram].pos != lead {
            let goals: FastSet<Pos> = std::iter::once(lead).collect();
            self.fist_walks(g, pid, ram, &goals, None);
        }
    }

    /// The badly wounded go home.
    fn fist_heals(&mut self, g: &mut Game, pid: usize, members: &[u32], at: Pos) {
        for uid in members.iter().copied() {
            let Some(unit) = g.units.get(&uid) else { continue };
            if unit.hp >= FIST_HEALS_UNDER || unit.moves_left <= 0.0 || breaker(g, uid) || g.wdist(unit.pos, at) > FIST_FIELD {
                continue;
            }
            let here = unit.pos;
            let home = (g.player_city_ids(pid).into_iter())
                .map(|cid| g.cities[&cid].pos)
                .min_by_key(|pos| (g.wdist(*pos, here), *pos));
            let Some(home) = home else { return };
            if g.wdist(home, here) > 1 {
                let goals: FastSet<Pos> = (g.wdisk(home, 1).into_iter())
                    .filter(|pos| dry(g, *pos) && g.unit_ids_at(*pos).is_empty())
                    .collect();
                self.fist_walks(g, pid, uid, &goals, None);
            }
            if g.units.get(&uid).is_some_and(|unit| unit.moves_left > 0.0) {
                let _ = g.apply(pid, &Action::Fortify { unit: uid });
            }
        }
    }

    /// Where `uid` can fight from, no nearer the city than `front`.
    fn fist_stands(&self, g: &Game, pid: usize, uid: u32, at: Pos, front: i32, storms: bool) -> FastSet<Pos> {
        let here = g.units[&uid].pos;
        let foes = hostiles_near(g, pid, at, 4);
        let free = |pos: Pos| {
            pos == here
                || dry(g, pos)
                    && g.city_at(pos).is_none()
                    && g.unit_ids_at(pos).iter().all(|other| {
                        let other = &g.units[other];
                        other.owner == pid && g.rules.units[other.kind].class != "military"
                    })
        };
        let far_enough = |pos: Pos| g.wdist(pos, at) >= front;
        let reach = if g.rules.units[g.units[&uid].kind].has_ranged_attack() {
            g.unit_attack_range(uid).max(1)
        } else {
            1
        };
        let marks = foes.iter().copied().chain(std::iter::once(at));
        let mut goals: FastSet<Pos> = FastSet::default();
        if storms && reach == 1 {
            goals.extend(g.wring(at, 1).into_iter().filter(|pos| free(*pos)));
            if goals.contains(&here) || g.route_step_to_any(uid, &goals).is_some() {
                return goals;
            }
            goals.clear();
        }
        if front == 1 {
            for mark in marks {
                for pos in g.wring(mark, reach) {
                    if free(pos)
                        && far_enough(pos)
                        && (reach == 1 || foes.iter().all(|foe| g.wdist(*foe, pos) > 1))
                        && !self.step_is_lethal(g, pid, uid, pos)
                    {
                        goals.insert(pos);
                    }
                }
            }
        }
        if goals.is_empty() {
            let ring = front.max(3);
            goals.extend(g.wring(at, ring).into_iter().filter(|pos| free(*pos)));
        }
        goals
    }

    /// The blow worth most from where `uid` stands, if one is worth it.
    pub(super) fn fist_strikes(&mut self, g: &mut Game, pid: usize, uid: u32, cid: u32, force: &[u32]) -> bool {
        let Some(unit) = g.units.get(&uid) else { return false };
        if unit.attacks_left <= 0 || unit.moves_left <= 0.0 {
            return false;
        }
        let Some(city) = CityView::of(g, cid).filter(|city| city.owner != pid) else {
            return false;
        };
        let spec = &g.rules.units[unit.kind];
        let (ranged, melee, hp) = (spec.has_ranged_attack(), spec.is_melee_capable(), f64::from(unit.hp));
        let loaded = !(spec.sets_up() && unit.moved && !g.siege_may_attack_after_moving(unit));
        // What the fist can do to the city in a turn from where it stands.
        let blows: f64 = (force.iter())
            .filter(|other| g.units.contains_key(other) && g.wdist(g.units[other].pos, city.pos) <= 3)
            .map(|other| {
                let (walls, health) = blow(g, pid, *other, &city);
                walls + health
            })
            .sum();
        let storms = self.fist_terms(g).is_some_and(|terms| terms.storm);
        let soon = blows * if storms { 5.0 } else { 3.0 } >= f64::from(city.hp + city.wall_hp);
        let frame = g.player_vision_frame(pid);
        let viewers = g.visibility_viewers(pid);
        let reach = if ranged { g.unit_attack_range(uid).max(1) } else { 1 };
        let mut best: Option<(f64, Action)> = None;
        let mut offer = |value: f64, action: Action| {
            if value > 0.0 && best.as_ref().is_none_or(|(most, _)| value > *most) {
                best = Some((value, action));
            }
        };
        for target in g.wdisk(unit.pos, reach) {
            if target == city.pos {
                if ranged && loaded && g.ranged_order_is_legal(pid, uid, target, frame.as_ref(), &viewers) {
                    let (walls, health) = blow(g, pid, uid, &city);
                    offer((walls + health) * if soon { 1.5 } else { 0.7 }, Action::Ranged { unit: uid, target });
                }
                if melee && !ranged && g.melee_order_is_legal(pid, uid, target) {
                    let (walls, health) = blow(g, pid, uid, &city);
                    let dealt = walls + health;
                    let Some((att, def)) = g.city_melee_exchange_strengths(uid, cid) else { continue };
                    let taken = g.expected_damage(def, att);
                    if f64::from(city.hp) <= health {
                        offer(1000.0, Action::Attack { unit: uid, target });
                    } else if self.fist.as_ref().is_some_and(|fist| fist.storming) && hp > taken + 3.0 && dealt > 4.0 {
                        offer(500.0 + dealt, Action::Attack { unit: uid, target });
                    } else if hp > taken * 1.25 + 10.0 && dealt > 4.0 {
                        let value = dealt * if soon { 1.6 } else { 0.5 } - 0.7 * taken;
                        offer(value, Action::Attack { unit: uid, target });
                    }
                }
                continue;
            }
            let Some(foe) = strongest_hostile_at(g, pid, target) else { continue };
            let health = f64::from(g.units[&foe].hp);
            let worth = |dealt: f64| dealt.min(health) + if dealt >= health { 50.0 } else { 0.2 * (100.0 - health) };
            if ranged && loaded && g.ranged_order_is_legal(pid, uid, target, frame.as_ref(), &viewers) {
                if let Some((att, def)) = g.ranged_strike_strengths(uid, foe, target) {
                    offer(worth(g.expected_damage(att, def)), Action::Ranged { unit: uid, target });
                }
            }
            if melee && !ranged && g.melee_order_is_legal(pid, uid, target) {
                if let Some((att, def)) = g.melee_exchange_strengths(uid, foe) {
                    let (dealt, taken) = (g.expected_damage(att, def), g.expected_damage(def, att));
                    if hp > taken * 1.25 + 10.0 {
                        offer(worth(dealt) - 0.8 * taken, Action::Attack { unit: uid, target });
                    }
                }
            }
        }
        let Some((_, action)) = best else { return false };
        let struck = g.apply(pid, &action).is_ok();
        if struck && g.cities.get(&cid).is_some_and(|city| city.owner == pid) {
            think!(self.journal(), Military, Strategy,
                   "The army takes {}", g.cities[&cid].name;
                   "fist: turn {} of it", g.turn; city.pos);
        }
        struck
    }
}
