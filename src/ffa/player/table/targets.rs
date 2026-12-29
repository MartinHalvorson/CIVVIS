//! Price reachable objectives and recognize threats using the current
//! border view, the player's own cities and prior ownership.
use super::{Action, Borders, Game, Order};
use civvis::shared_sort::SharedSort;

// When a pact is about to lapse and an army is already in sight, cover
// an empty border city with a nearby reserve. Never strip a garrison.
pub(super) fn cover(v: &Game, pid: usize, rival: usize, postwar: bool) -> Option<Order> {
    let military = |owner| {
        v.player_unit_ids(owner)
            .into_iter()
            .filter_map(|id| {
                let u = &v.units[&id];
                let unit = &v.rules.units[u.kind];
                (unit.class == "military" && u.hp >= 55 && unit.domain.as_deref() != Some("air"))
                    .then_some(u)
            })
            .collect::<Vec<_>>()
    };
    let theirs = military(rival);
    if theirs.len() < 2 {
        return None;
    }
    let mine = military(pid);
    for city in v.player_city_ids(pid) {
        let home = v.cities[&city].pos;
        if mine.iter().any(|u| u.pos == home)
            || theirs
                .iter()
                .filter(|u| {
                    v.map.distance(home, u.pos) <= 4 && (!postwar || v.player_can_see(pid, u.pos))
                })
                .count()
                < 2
        {
            continue;
        }
        let guard = mine
            .iter()
            .filter(|u| {
                (!postwar || (u.linked_to.is_none() && v.unit_ids_at(u.pos).len() == 1))
                    && u.moves_left > 0.
                    && v.city_at(u.pos).is_none()
                    && v.map.distance(home, u.pos) <= 2
                    && v.rules.units[u.kind].domain.as_deref() != Some("sea")
                    && v.reachable(u.id).contains(&home)
            })
            .max_by(|a, b| {
                v.unit_strength(a, true)
                    .total_cmp(&v.unit_strength(b, true))
            });
        if let Some(unit) = guard {
            let action = Action::MoveTo {
                unit: unit.id,
                to: home,
            };
            let mut test = v.speculative_clone();
            if test.apply(pid, &action).is_ok()
                && test.units.get(&unit.id).is_some_and(|u| u.pos == home)
            {
                if postwar {
                    if exposed(v, test, pid, rival, city, &theirs) {
                        return Some(Order::new(action, "postwar_guard"));
                    }
                    continue;
                }
                return Some(Order::new(action, "pact_expiring"));
            }
        }
    }
    None
}

// Save a reserve for an unwalled town that it can reinforce. Allow
// one 20 HP upkeep tick over half health for uncertain turn order, and
// require the strongest visible taker to be within five after cover.
fn exposed(
    v: &Game,
    mut guard: Game,
    pid: usize,
    rival: usize,
    city: u32,
    army: &[&civvis::game::Unit],
) -> bool {
    let c = &v.cities[&city];
    let gain = guard.city_strength(city) - v.city_strength(city);
    if c.wall_hp > 0 || c.hp < 120 || gain <= 0. {
        return false;
    }
    // A neutral movement query stops at our closed border. Test only
    // on the disposable player view. The sole real order is a walk.
    if !v.has_open_borders(rival, pid) {
        let war = Action::DeclareWar { player: rival };
        if !guard
            .legal_actions_within(pid, super::ActionFamilies::DIPLOMACY)
            .contains(&war)
            || guard.apply(pid, &war).is_err()
        {
            return false;
        }
    }
    army.iter()
        .filter(|u| {
            v.map.distance(c.pos, u.pos) <= 2
                && v.player_can_see(pid, u.pos)
                && v.rules.units[u.kind].is_melee_capable()
                && guard.attack_reach(u.id).contains(&c.pos)
        })
        .filter_map(|u| v.city_melee_exchange_strengths(u.id, city))
        .map(|(attack, defense)| attack - defense)
        .max_by(f64::total_cmp)
        .is_some_and(|edge| edge >= 0. && edge <= gain + 5.)
}

#[derive(Default)]
pub(super) struct Objective {
    pub(super) reach: bool,
    pub(super) can_take: bool,
    pub(super) can_raid: bool,
    pub(super) nearest: Option<i32>,
    pub(super) damage: i32,
}

pub(super) fn objective(v: &Game, pid: usize, j: usize) -> Objective {
    let mut goal = Objective::default();
    let force = v.player_unit_ids(pid);
    let home = v.player_city_ids(pid);
    for id in v.player_city_ids(j) {
        let c = &v.cities[&id];
        if let Some(d) = home
            .iter()
            .map(|cid| v.map.distance(c.pos, v.cities[cid].pos))
            .min()
        {
            goal.nearest = Some(goal.nearest.unwrap_or(i32::MAX).min(d));
        }
        if !v.player_can_see(pid, c.pos) {
            continue;
        }
        let mut taker = false;
        let mut strength = 0.;
        let mut ranged = 0.;
        let mut available = 0;
        for uid in &force {
            let u = &v.units[uid];
            if u.hp < 65 || v.map.distance(c.pos, u.pos) > 4 {
                continue;
            }
            let spec = &v.rules.units[u.kind];
            if spec.class != "military" {
                continue;
            }
            available += 1;
            if spec.is_melee_capable() {
                strength = v.unit_strength(u, false).max(strength);
                taker |=
                    spec.domain.as_deref() != Some("sea") || v.attack_reach(*uid).contains(&c.pos);
            }
            if spec.has_ranged_attack() {
                ranged = v
                    .unit_bombard_strength(u)
                    .max(v.unit_ranged_strength(u))
                    .max(ranged);
            }
        }
        goal.reach |= available >= 2;
        if taker {
            let defense = v.city_strength(id);
            let damaged = (200 - c.hp).max(0);
            goal.damage = goal.damage.max(damaged);
            goal.can_take |= (available >= 3 || c.hp <= 65 && available >= 2)
                && strength >= defense - 7.
                && (c.wall_hp < 40 || ranged >= defense + 3.);
            if available >= 2 && !goal.can_take {
                goal.can_raid |= v.map.disk(c.pos, 2).into_iter().any(|pos| {
                    v.player_can_see(pid, pos)
                        && v.map.get(pos).is_some_and(|tile| {
                            tile.owner_city == Some(id)
                                && !tile.pillaged
                                && tile.improvement.is_some()
                                && tile.resource.is_some()
                        })
                });
            }
        }
    }
    goal
}

// A declaration costs a binding peace window. Consider an offensive
// order only for a supported city which can fall in the same turn.
// The input here is a redacted board with the mean blow. Neither the
// hidden garrison beyond sight nor the host's random combat roll is read.
pub(super) fn capture(v: &Game, pid: usize, rival: usize) -> Option<[Order; 2]> {
    let home = v.player_city_ids(pid);
    let units = v.player_unit_ids(pid);
    let mut best = None;
    let mut value = 0;
    for city in v.player_city_ids(rival) {
        let c = &v.cities[&city];
        if c.hp > 18
            || c.wall_hp > 0
            || !v.player_can_see(pid, c.pos)
            || !home
                .iter()
                .any(|id| v.map.distance(v.cities[id].pos, c.pos) <= 8)
        {
            continue;
        }
        let mut support = units
            .iter()
            .filter_map(|id| {
                let u = &v.units[id];
                (u.hp >= 65
                    && v.rules.units[u.kind].class == "military"
                    && v.map.distance(u.pos, c.pos) <= 2)
                    .then_some(u)
            })
            .collect::<Vec<_>>();
        let nearby = v
            .player_unit_ids(rival)
            .iter()
            .filter(|id| {
                let unit = &v.units[*id];
                v.rules.units[unit.kind].class == "military" && v.map.distance(unit.pos, c.pos) <= 2
            })
            .count();
        if support.len() < 2 || support.len() <= nearby {
            continue;
        }
        support.sort_by_shared(|x, y| {
            v.unit_strength(y, false)
                .total_cmp(&v.unit_strength(x, false))
        });
        for u in support {
            if u.moves_left <= 0.
                || !v.rules.units[u.kind].is_melee_capable()
                || v.map.distance(c.pos, u.pos) != 1
                || v.unit_strength(u, false) < v.city_strength(city)
            {
                continue;
            }
            let declare = Action::DeclareWar { player: rival };
            let attack = Action::Attack {
                unit: u.id,
                target: c.pos,
            };
            let mut test = v.speculative_clone();
            if test.apply(pid, &declare).is_err()
                || test.apply(pid, &attack).is_err()
                || !test
                    .cities
                    .get(&city)
                    .is_some_and(|taken| taken.owner == pid)
                || !test
                    .units
                    .get(&u.id)
                    .is_some_and(|survivor| survivor.hp >= 35)
            {
                continue;
            }
            let payoff = c.pop.max(1) + if c.original_owner == pid { 5 } else { 0 };
            if payoff > value {
                value = payoff;
                best = Some([
                    Order::new(declare, "war_for_city"),
                    Order::new(attack, "take_city"),
                ]);
            }
            break;
        }
    }
    best
}

// The ordinary planner can see a threat to our home majority before
// a founder reaches the victory threshold. Do not bind ourselves to
// peace or suppress that planner's local defence in the meantime.
pub(super) fn home_spread(v: &Game, pid: usize, j: usize) -> bool {
    if !v.effective_victory_conditions().religious {
        return false;
    }
    let Some(faith) = v.players[j].religion.as_deref() else {
        return false;
    };
    if v.civ_follows_religion(pid, faith) {
        return false;
    }
    let homes = v.player_city_ids(pid);
    v.player_unit_ids(j).iter().any(|uid| {
        let u = &v.units[uid];
        u.religion.as_deref() == Some(faith)
            && u.charges > 0
            && v.rules.units[u.kind].religious_spread > 0.
            && v.player_can_see(pid, u.pos)
            && v.unit_visible_to(*uid, pid)
            && homes
                .iter()
                .any(|id| v.map.distance(u.pos, v.cities[id].pos) <= 6)
    })
}

pub(super) struct Home {
    at: civvis::Pos,
    last_turn: u32,
    capital: bool,
}

impl Borders {
    // A name in the fog is insufficient. We must have held this town on
    // a recent turn, see its new owner and have a plausible force nearby.
    // Never break a pact or open a front to get a city back.
    pub(super) fn recovery(&mut self, v: &Game, pid: usize, finishing: bool) -> Option<u32> {
        let now = v.turn;
        self.held
            .retain(|_, h| now >= h.last_turn && now - h.last_turn <= 6);
        for id in v.player_city_ids(pid) {
            let c = &v.cities[&id];
            self.held.insert(
                id,
                Home {
                    at: c.pos,
                    last_turn: now,
                    capital: c.is_capital,
                },
            );
        }
        if !v.at_war_with_a_major(pid) {
            return None;
        }
        let units = v.player_unit_ids(pid);
        self.held
            .iter()
            .filter_map(|(&id, h)| {
                if now == h.last_turn || finishing && !h.capital || !v.player_can_see(pid, h.at) {
                    return None;
                }
                let c = v.cities.get(&id)?;
                if c.pos != h.at
                    || !v.players[c.owner].is_major()
                    || !v.is_at_war(pid, c.owner)
                    || (c.original_owner != pid && c.occupied_from != Some(pid))
                {
                    return None;
                }
                let defense = v.city_strength(id);
                let mut ready = 0;
                let mut taker = false;
                for u in units.iter().map(|i| &v.units[i]) {
                    let spec = &v.rules.units[u.kind];
                    if u.moves_left <= 0.
                        || u.hp < 60
                        || spec.class != "military"
                        || spec.domain.as_deref() == Some("air")
                        || v.wdist(c.pos, u.pos) > 3
                    {
                        continue;
                    }
                    ready += 1;
                    taker |= spec.is_melee_capable()
                        && v.unit_strength(u, false) >= defense - 8.
                        && (spec.domain.as_deref() != Some("sea")
                            || v.attack_reach(u.id).contains(&c.pos));
                }
                (taker && (ready >= 2 || c.hp <= 25 && c.wall_hp == 0)).then_some((
                    h.capital,
                    h.last_turn,
                    c.pop,
                    std::cmp::Reverse(c.hp),
                    id,
                ))
            })
            .max()
            .map(|(_, _, _, _, id)| id)
    }
}
