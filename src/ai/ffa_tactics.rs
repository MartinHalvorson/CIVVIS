//! Timed combat for an opt-in, private simultaneous FFA planning seat.
//!
//! A short turn can end before the ordinary army plan gets to a besieged city.
//! Use stationary shots and one-step retreats while orders remain. Decide on
//! a new player observation after each result. In an existing war the caller
//! may then ask for a short assault on a visible frontier city, including
//! a legal ground pillage underfoot. It may instead name one lost town to
//! recover. The ordinary seat owns the remaining orders, city dispositions,
//! diplomacy and end of turn.

use crate::game::{wounded_penalty, Action, ActionFamilies, Game, Unit};
use crate::shared_sort::SharedSort;
use crate::Pos;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

mod assault;
pub use assault::{assault, recover, AssaultReport};

const MAX_ORDERS: usize = 4;

fn seat_view(game: &mut Game, pid: usize) -> Game {
    game.flush_deferred_visibility_if_pending();
    game.player_decision_view(pid)
}

/// Receipts on this seat's planning board. Simultaneous commit can still
/// drop a planned order after another seat moves.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct DefenseReport {
    pub attempted: usize,
    pub applied: usize,
    pub refused: usize,
}

/// Spend up to four of this turn's remaining inputs. A refused order spends
/// an input and rules out its source and destination for the rest of the pass.
/// Zero leaves the planning board untouched. Never ends the turn.
pub fn defend(game: &mut Game, pid: usize, remaining: usize) -> DefenseReport {
    let mut report = DefenseReport::default();
    let mut refused = Vec::new();
    for left in (1..=remaining.min(MAX_ORDERS)).rev() {
        if game.current != pid
            || game.players.get(pid).is_none_or(|seat| !seat.alive)
            || game.is_finished()
            || !game.at_war_with_a_major(pid)
        {
            break;
        }
        let Some(order) = choose(&seat_view(game, pid), pid, left, &refused) else {
            break;
        };
        report.attempted += 1;
        if game.apply(pid, &order.action()).is_ok() {
            report.applied += 1;
        } else {
            report.refused += 1;
            refused.push(order);
        }
    }
    report
}

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
enum Source {
    City(u32),
    Shooter(u32),
    Civilian(u32),
}

#[derive(Clone, Copy)]
struct Order {
    source: Source,
    target: Pos,
}

impl Order {
    fn action(self) -> Action {
        let target = self.target;
        match self.source {
            Source::City(city) => Action::CityStrike { city, target },
            Source::Shooter(unit) => Action::Ranged { unit, target },
            Source::Civilian(unit) => Action::Move { unit, to: target },
        }
    }

    fn blocked(self, refused: &[Self]) -> bool {
        refused
            .iter()
            .any(|r| r.source == self.source || r.target == self.target)
    }
}

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
enum Risk {
    Bombardment,
    Builder,
    Breach,
    Settler,
    City,
    Capital,
}

#[derive(Clone, Copy)]
struct Threat {
    risk: Risk,
    loss: i32,
    /// Damage sufficient to stop the threat. At a city that can hit back
    /// the attacker must survive the return blow to take the city.
    needed: i32,
}

impl Threat {
    fn against_city(g: &Game, enemy: &Unit, cid: u32) -> Option<Self> {
        let city = &g.cities[&cid];
        let spec = &g.rules.units[enemy.kind];
        let distance = g.wdist(enemy.pos, city.pos);
        let can_take =
            spec.is_melee_capable() && g.unit_can_melee_target_domain(enemy.id, city.pos);
        // At zero HP a mobile unit can close and take the city without
        // an exchange. Only price an approach the engine says is in reach.
        if city.hp == 0
            && can_take
            && (2..=3).contains(&distance)
            && g.attack_reach(enemy.id).binary_search(&city.pos).is_ok()
        {
            return Some(Self {
                risk: if city.is_capital {
                    Risk::Capital
                } else {
                    Risk::City
                },
                loss: 0,
                needed: enemy.hp,
            });
        }
        let melee = distance == 1 && can_take;
        let (attack, defense) = if melee {
            g.city_melee_exchange_strengths(enemy.id, cid)?
        } else if spec.has_ranged_attack()
            && !g.is_embarked(enemy)
            && distance <= g.unit_attack_range(enemy.id)
            && g.unit_has_line_of_sight(enemy.id, city.pos)
        {
            g.ranged_city_strengths(enemy.id, cid)?
        } else {
            return None;
        };
        // Another seat may receive its upkeep before it acts. A unit that
        // appears unable to survive the exchange may heal on this tile.
        // Use only the recovery available on the observed board.
        let ready_hp = if melee && city.hp > 0 && enemy.hp < 100 {
            (enemy.hp + g.unit_heal_rate(enemy.id)).clamp(enemy.hp, 100)
        } else {
            enemy.hp
        };
        let attack = attack + (wounded_penalty(enemy.hp) - wounded_penalty(ready_hp));
        let blow = g.expected_city_damage(attack, defense).round() as i32;
        let damage = Game::city_damage_through_walls(blow, city.wall_hp, g.city_max_wall_hp(city));
        let retaliation = if melee && city.hp > 0 {
            low_blow(g, defense, attack)
        } else {
            0
        };
        if melee && damage >= city.hp && ready_hp > retaliation {
            return Some(Self {
                risk: if city.is_capital {
                    Risk::Capital
                } else {
                    Risk::City
                },
                loss: damage,
                needed: enemy.hp.min(ready_hp - retaliation),
            });
        }
        // A siege battery can take the outer defenses down even when the
        // city itself loses almost no health. Ignore incidental arrow fire.
        if city.hp == 0 {
            return None;
        }
        let loss = damage
            + if spec.siege {
                blow.min(city.wall_hp)
            } else {
                0
            };
        let risk = if damage * 2 >= city.hp {
            Risk::Breach
        } else if !melee && loss >= 10 {
            Risk::Bombardment
        } else {
            return None;
        };
        Some(Self {
            risk,
            loss,
            needed: enemy.hp,
        })
    }
}

/// Use the game's lowest roll without sampling its random stream. The
/// league rules have a single face, so this is the actual damage there.
fn low_blow(g: &Game, attack: f64, defense: f64) -> i32 {
    (g.combat_centre(attack, defense) * g.combat_roll_min())
        .round()
        .clamp(1.0, 100.0) as i32
}

#[derive(Clone, Copy)]
struct Shot {
    order: Order,
    damage: i32,
}

struct Target {
    id: u32,
    threat: Threat,
    shots: Vec<Shot>,
}

/// A possible capture takes priority over an easy kill elsewhere. Combat
/// strength can change before the other seat commits. Among comparable
/// emergencies prefer a threat the remaining independent shots can stop,
/// preserving flexible shooters when the same save is available.
#[derive(Eq, Ord, PartialEq, PartialOrd)]
struct Rank {
    capture: bool,
    preventable: bool,
    risk: Risk,
    inputs: Reverse<usize>,
    loss: i32,
    alternatives: Reverse<usize>,
    fixed: bool,
    useful: i32,
}

#[derive(Default)]
struct Emergency {
    targets: BTreeMap<Pos, Target>,
    civilians: BTreeMap<u32, Risk>,
    unsafe_cities: BTreeSet<u32>,
}

impl Emergency {
    fn assess(g: &Game, pid: usize) -> Self {
        let homes = g.player_city_ids(pid);
        let civilians: Vec<_> = g
            .units
            .values()
            .filter(|u| {
                u.owner == pid
                    && matches!(u.kind.as_str(), "settler" | "builder")
                    && g.city_at(u.pos).is_none()
                    && !g.is_embarked(u)
                    && !g.unit_ids_at(u.pos).iter().any(|id| {
                        let guard = &g.units[id];
                        guard.owner == pid && g.unit_kind_is_military(guard.kind)
                    })
            })
            .collect();
        let mut threats = Self::default();
        for enemy in g.units.values() {
            let spec = &g.rules.units[enemy.kind];
            if enemy.owner == pid
                || !g.players[enemy.owner].is_major()
                || !g.is_at_war(pid, enemy.owner)
                || spec.class != "military"
                || spec.domain.as_deref() == Some("air")
            {
                continue;
            }
            let city = homes
                .iter()
                .filter_map(|&cid| {
                    let t = Threat::against_city(g, enemy, cid)?;
                    if t.risk >= Risk::City {
                        threats.unsafe_cities.insert(cid);
                    }
                    Some(t)
                })
                .max_by_key(|t| (t.risk, t.loss));
            let raid = threats.raid(g, enemy, &civilians);
            let danger = city
                .into_iter()
                .chain(raid)
                .max_by_key(|t| (t.risk, t.loss));
            let Some(threat) = danger else { continue };
            // Plot strikes choose their own defender. Skip ambiguous plots
            // and units sheltered in a city or defending district.
            if g.city_at(enemy.pos).is_none()
                && g.defending_district_at(enemy.pos).is_none()
                && !g
                    .unit_ids_at(enemy.pos)
                    .iter()
                    .any(|&id| id != enemy.id && g.unit_kind_is_military(g.units[&id].kind))
            {
                threats.targets.insert(
                    enemy.pos,
                    Target {
                        id: enemy.id,
                        threat,
                        shots: Vec::new(),
                    },
                );
            }
        }
        threats
    }

    fn raid(&mut self, g: &Game, enemy: &Unit, civilians: &[&Unit]) -> Option<Threat> {
        // The reach envelope assumes fresh movement and only predicts danger.
        // Query it once per nearby enemy, including mounted approaches.
        let mut reach = None;
        civilians
            .iter()
            .filter_map(|u| {
                if g.wdist(enemy.pos, u.pos) > 3
                    || !g.unit_can_melee_target_domain(enemy.id, u.pos)
                    || reach
                        .get_or_insert_with(|| g.threat_reach_arc(enemy.id))
                        .binary_search(&u.pos)
                        .is_err()
                {
                    return None;
                }
                let risk = if u.kind == "settler" {
                    Risk::Settler
                } else {
                    Risk::Builder
                };
                self.civilians.insert(u.id, risk);
                Some(risk)
            })
            .max()
            .map(|risk| Threat {
                risk,
                loss: 0,
                needed: enemy.hp,
            })
    }

    fn shelter(&self, g: &Game, refused: &[Order]) -> Option<(Rank, Order)> {
        self.civilians
            .iter()
            .filter_map(|(&id, &risk)| {
                let unit = &g.units[&id];
                if unit.linked_to.is_some() || unit.moves_left <= 0.0 {
                    return None;
                }
                let order = g.nbrs(unit.pos).into_iter().find_map(|target| {
                    let cid = g.city_at(target)?;
                    let city = &g.cities[&cid];
                    let order = Order {
                        source: Source::Civilian(id),
                        target,
                    };
                    (city.owner == unit.owner
                        && city.hp >= 100
                        && !self.unsafe_cities.contains(&cid)
                        && !order.blocked(refused)
                        && g.can_move(id, target))
                    .then_some(order)
                })?;
                let rank = Rank {
                    capture: false,
                    preventable: true,
                    risk,
                    inputs: Reverse(1),
                    loss: 0,
                    alternatives: Reverse(0),
                    fixed: false,
                    useful: 0,
                };
                Some((rank, order))
            })
            .max_by_key(|(rank, _)| rank.risk)
    }

    fn shots(&mut self, g: &Game, pid: usize, refused: &[Order]) -> BTreeMap<Source, usize> {
        let mut choices = BTreeMap::new();
        for action in g
            .legal_actions_within(pid, ActionFamilies::STRIKES)
            .into_iter()
            .chain(g.legal_unit_strike_actions(pid))
        {
            let (source, target) = match action {
                Action::CityStrike { city, target } => (Source::City(city), target),
                Action::Ranged { unit, target } => (Source::Shooter(unit), target),
                _ => continue,
            };
            let Some(victim) = self.targets.get_mut(&target) else {
                continue;
            };
            let order = Order { source, target };
            if order.blocked(refused) {
                continue;
            }
            let strengths = match source {
                Source::City(city) => g.city_unit_strike_strengths(city, victim.id),
                Source::Shooter(unit) => g.ranged_strike_strengths(unit, victim.id, target),
                Source::Civilian(_) => None,
            };
            let Some((attack, defense)) = strengths else {
                continue;
            };
            *choices.entry(source).or_insert(0) += 1;
            victim.shots.push(Shot {
                order,
                damage: low_blow(g, attack, defense),
            });
        }
        choices
    }
}

fn choose(g: &Game, pid: usize, left: usize, refused: &[Order]) -> Option<Order> {
    let _memo = g.query_memo();
    if !g.legal_city_disposition_actions(pid).is_empty() {
        return None;
    }
    let mut emergency = Emergency::assess(g, pid);
    let mut best = emergency.shelter(g, refused);
    if emergency.targets.is_empty() {
        return best.map(|(_, order)| order);
    }
    let choices = emergency.shots(g, pid, refused);
    for target in emergency.targets.values_mut() {
        let threat = target.threat;
        // For each possible first order count the strongest remaining
        // independent shots. Commit only the first, even for a certain kill.
        target.shots.sort_by_key_shared(|s| Reverse(s.damage));
        for shot in &target.shots {
            let source = shot.order.source;
            let mut remaining = threat.needed - shot.damage;
            let mut inputs = 1;
            for other in &target.shots {
                if remaining <= 0 || inputs == left {
                    break;
                }
                if other.order.source != source {
                    inputs += 1;
                    remaining -= other.damage;
                }
            }
            let rank = Rank {
                capture: threat.risk >= Risk::City,
                preventable: remaining <= 0,
                risk: threat.risk,
                inputs: Reverse(inputs),
                loss: threat.loss,
                alternatives: Reverse(choices[&source]),
                fixed: matches!(source, Source::City(_)),
                useful: shot.damage.min(threat.needed),
            };
            if best.as_ref().is_none_or(|(old, _)| rank > *old) {
                best = Some((rank, shot.order));
            }
        }
    }
    best.map(|(_, order)| order)
}

#[cfg(test)]
mod tests;
