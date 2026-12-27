//! Cities no soldier can walk or land beside: mountains close the ground round
//! them on one side and cliffs on the other, and an Encampment may stand in the
//! one pass between. Two worlds of a hundred came down to such a city (seeds
//! 7267 and 7286), bombed to its last health every turn for hundreds of turns
//! with an army at the foot of the cliff. A Giant Death Robot with Enhanced
//! Mobility jumps in.

use super::*;

/// Tiles past which the ground round a city counts as open.
#[allow(non_snake_case)]
#[inline(always)]
fn SEALED_GROUND() -> usize { crate::ai::knobs::z(1524, 60) }

/// Tiles a robot fires from, inside the sealed ground.
#[allow(non_snake_case)]
#[inline(always)]
fn ROBOT_RANGE() -> i32 { crate::ai::knobs::i(1396, 3) }

/// A city no unit walks to or lands beside, and the ground that is shut in
/// with it.
pub(super) struct SealedCity {
    pub(super) id: u32,
    pub(super) pos: Pos,
    pub(super) ground: BTreeSet<Pos>,
}

fn robot() -> Name {
    crate::name!("giant_death_robot")
}

impl AdvancedAi {
    /// The ground round the city at `pos` that nothing walks or sails into
    /// from outside. `None` where there is a way in, or where we hold a city
    /// inside and train soldiers there.
    pub(super) fn sealed_ground(g: &Game, pid: usize, pos: Pos) -> Option<BTreeSet<Pos>> {
        let mut ground = BTreeSet::from([pos]);
        let mut edge = vec![pos];
        while let Some(from) = edge.pop() {
            let wet = g.rules.is_water(g.map.get(from)?);
            for to in g.nbrs(from) {
                let Some(tile) = g.map.get(to) else { continue };
                // Nobody walks through an Encampment that still stands.
                let gate = g
                    .defending_district_at(to)
                    .is_some_and(|cid| g.cities[&cid].owner != pid);
                if ground.contains(&to) || gate || !g.rules.is_passable(tile) {
                    continue;
                }
                // A City Center opens the cliffs it stands on.
                let shore = if wet { to } else { from };
                if g.rules.is_water(tile) != wet
                    && g.map.has_cliff_edge(from, to)
                    && g.city_at(shore).is_none()
                {
                    continue;
                }
                if ground.len() >= SEALED_GROUND()
                    || g.city_at(to).is_some_and(|cid| g.cities[&cid].owner == pid)
                {
                    return None;
                }
                ground.insert(to);
                edge.push(to);
            }
        }
        Some(ground)
    }

    /// The sealed cities it is time for: once no rival civilization is left,
    /// or no city we know of is open to anybody on foot. The uranium of a
    /// robot is a device's, so it waits for that.
    pub(super) fn final_war_sealed_cities(g: &Game, pid: usize) -> Vec<SealedCity> {
        if !fights_the_final_war(g, pid) {
            return Vec::new();
        }
        let alone = !Self::final_war_has_a_rival(g, pid);
        let mut sealed = Vec::new();
        for city in g.cities.values() {
            if !final_war_enemy(g, pid, city.owner) || !g.players[pid].explored.contains(&city.pos)
            {
                continue;
            }
            match Self::sealed_ground(g, pid, city.pos) {
                Some(ground) => sealed.push(SealedCity {
                    id: city.id,
                    pos: city.pos,
                    ground,
                }),
                None if alone => {}
                None => return Vec::new(),
            }
        }
        sealed
    }

    /// Whether a robot has a sealed city to jump to and none of ours stands
    /// ready for it.
    pub(super) fn final_war_wants_a_robot(g: &Game, pid: usize) -> bool {
        fights_the_final_war(g, pid)
            && !g
                .player_unit_ids(pid)
                .into_iter()
                .any(|uid| g.units[&uid].kind == robot())
            && !Self::final_war_sealed_cities(g, pid).is_empty()
    }

    /// Robots go into the sealed cities. Returns the units that took their
    /// orders here.
    pub(in crate::ai::advanced) fn final_war_jump_in(
        &mut self,
        g: &mut Game,
        pid: usize,
        claimed: &BTreeSet<u32>,
    ) -> BTreeSet<u32> {
        let mut ordered = BTreeSet::new();
        let robots: Vec<(u32, i32)> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| !claimed.contains(uid) && g.units[uid].moves_left > 0.0)
            .filter_map(|uid| Some((uid, g.jump_reach(&g.units[&uid])?)))
            .collect();
        if robots.is_empty() {
            return ordered;
        }
        for (uid, reach) in robots {
            let sealed = Self::final_war_sealed_cities(g, pid);
            let here = g.units[&uid].pos;
            let Some(city) = sealed
                .iter()
                .min_by_key(|city| (g.wdist(here, city.pos), city.id))
            else {
                break;
            };
            let acted = if city.ground.contains(&here) {
                Self::final_war_storm(g, pid, uid, city)
            } else {
                self.final_war_jump(g, pid, uid, reach, city)
            };
            if acted {
                ordered.insert(uid);
                self.force_groups_dirty = true;
            }
        }
        ordered
    }

    /// A robot outside: the jump if it can make it now, otherwise the way to
    /// where it can.
    fn final_war_jump(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        reach: i32,
        city: &SealedCity,
    ) -> bool {
        let landing = g
            .jump_destinations(pid, uid)
            .into_iter()
            .filter(|pos| city.ground.contains(pos))
            .min_by_key(|pos| (g.wdist(*pos, city.pos), *pos));
        if let Some(to) = landing {
            if g.apply(pid, &Action::Jump { unit: uid, to }).is_ok() {
                think!(self.journal(), Military, Decision,
                    "A Giant Death Robot jumps in beside {}", g.cities[&city.id].name;
                    "mountains, cliffs or an Encampment close the ground round it, and no soldier can walk or land there";
                    to);
                return true;
            }
        }
        // Where it could jump from, by how near the ground inside is. A tile
        // held by a zone of control lets nobody jump.
        let gap = |g: &Game, pos: Pos| {
            let inside = city.ground.iter().filter(|spot| **spot != city.pos);
            inside.map(|spot| g.wdist(pos, *spot)).min()
        };
        let here = g.units[&uid].pos;
        let mut launch: HashSet<Pos> = HashSet::new();
        for spot in &city.ground {
            for pos in g.wdisk(*spot, reach) {
                if launch.contains(&pos) || city.ground.contains(&pos) {
                    continue;
                }
                let held = g.nbrs(pos).into_iter().any(|near| {
                    g.city_at(near)
                        .is_some_and(|cid| g.cities[&cid].owner != pid)
                        || g.defending_district_at(near)
                            .is_some_and(|cid| g.cities[&cid].owner != pid)
                });
                if !held
                    && gap(g, pos).is_some_and(|gap| gap <= reach)
                    && (pos == here || g.can_stop(uid, pos))
                {
                    launch.insert(pos);
                }
            }
        }
        if launch.contains(&here) {
            let unit = &g.units[&uid];
            if unit.moves_left < g.unit_max_moves(uid) {
                return true;
            }
            // It stood there with all its movement and could not jump: it does
            // not see the ground, or somebody is on it. Nearer it may.
            let near = gap(g, here);
            launch.retain(|pos| gap(g, *pos) < near);
        }
        let mut moved = false;
        for _ in 0..12 {
            let Some(unit) = g.units.get(&uid) else {
                return true;
            };
            if unit.moves_left <= 0.0 || launch.contains(&unit.pos) {
                break;
            }
            let Some(to) = g.route_step_to_any(uid, &launch) else {
                break;
            };
            if g.apply(pid, &Action::Move { unit: uid, to }).is_err() {
                break;
            }
            moved = true;
        }
        moved
    }

    /// A robot inside: its shot while walls stand, and then the city.
    fn final_war_storm(g: &mut Game, pid: usize, uid: u32, city: &SealedCity) -> bool {
        let mut acted = false;
        for _ in 0..12 {
            let Some(unit) = g.units.get(&uid) else {
                return true;
            };
            let Some(target) = g.cities.get(&city.id).filter(|city| city.owner != pid) else {
                break;
            };
            let (gap, walls) = (g.wdist(unit.pos, city.pos), target.wall_hp > 0);
            let ready = unit.attacks_left > 0 && unit.moves_left > 0.0;
            let enter = gap <= 1 && !walls;
            let order = if enter && g.can_move(uid, city.pos) {
                Some(Action::Move {
                    unit: uid,
                    to: city.pos,
                })
            } else if enter && ready {
                Some(Action::Attack {
                    unit: uid,
                    target: city.pos,
                })
            } else if walls && ready && gap <= ROBOT_RANGE() {
                Some(Action::Ranged {
                    unit: uid,
                    target: city.pos,
                })
            } else if gap > 1 && unit.moves_left > 0.0 {
                g.route_step(uid, city.pos, 1)
                    .map(|to| Action::Move { unit: uid, to })
            } else {
                None
            };
            if !order.is_some_and(|order| g.apply(pid, &order).is_ok()) {
                break;
            }
            acted = true;
        }
        acted
    }
}
