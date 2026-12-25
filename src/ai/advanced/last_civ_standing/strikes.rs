//! The final war's launch orders: every device that buys more than it costs,
//! aimed first where a soldier of ours can walk in behind the blast.

use super::*;

/// Launches a seat orders in one turn.
const FINAL_WAR_STRIKES_A_TURN: usize = 12;

/// Production a strike must be worth before it is ordered: a device's own
/// cost, less what waiting another turn to use it is worth.
const FINAL_WAR_STRIKE_FLOOR: f64 = 500.0;

/// Soldiers brought up behind one strike.
const STRIKE_GROUP: usize = 4;

/// Turns the second soldier may still have to march for a city to be the
/// next one struck.
const STRIKE_GROUP_TURNS: i32 = 8;

/// Tiles from the city they wait at: outside the blast and its guns, inside
/// a tank's day of it.
pub(super) const STRIKE_STAGE: i32 = 4;

impl AdvancedAi {
    /// Turns until a soldier of ours that can take a city stands in `city`,
    /// read as the crow flies.
    pub(super) fn final_war_taker_turns(g: &Game, pid: usize, target: Pos) -> Option<i32> {
        let coastal = g
            .nbrs(target)
            .into_iter()
            .any(|pos| g.map.get(pos).is_some_and(|tile| g.rules.is_water(tile)));
        g.units
            .values()
            .filter(|unit| unit.owner == pid && unit.hp > 50)
            .filter_map(|unit| {
                let spec = &g.rules.units[unit.kind];
                if spec.class != "military"
                    || !spec.is_melee_capable()
                    || (spec.domain.as_deref() == Some("sea") && !coastal)
                {
                    return None;
                }
                let pace = (spec.moves as i32).max(1);
                Some((g.wdist(unit.pos, target) + pace - 1) / pace)
            })
            .min()
    }

    /// The odds that soldiers of ours stand in `target` before it heals,
    /// struck now. One is stopped by the first unit in its way, so two are
    /// asked for. Bombs dropped for soldiers three to seven turns out took
    /// nothing: one world's strongest empire struck Erdenet nine times in 22
    /// turns for a tank that never came nearer than two.
    fn final_war_taker_odds(g: &Game, pid: usize, target: Pos) -> f64 {
        let mut turns: Vec<i32> = Self::final_war_takers(g, pid, target)
            .into_iter()
            .map(|(turns, _)| turns)
            .collect();
        turns.sort_unstable();
        let second = turns.get(1).is_some_and(|turns| *turns <= 3);
        let first = match turns.first() {
            Some(0 | 1) => 0.75,
            Some(2) => 0.6,
            Some(3) => 0.2,
            _ => return 0.0,
        };
        first + if second { 0.2 } else { 0.0 }
    }

    /// Our soldiers that can take a city at `target`, with the turns each
    /// needs as the crow flies.
    pub(super) fn final_war_takers(g: &Game, pid: usize, target: Pos) -> Vec<(i32, u32)> {
        g.player_unit_ids(pid)
            .into_iter()
            .filter_map(|uid| {
                let unit = &g.units[&uid];
                let spec = &g.rules.units[unit.kind];
                if spec.class != "military"
                    || !spec.is_melee_capable()
                    || spec.domain.as_deref().unwrap_or("land") != "land"
                    || unit.hp <= 50
                {
                    return None;
                }
                let pace = (spec.moves as i32).max(1);
                Some(((g.wdist(unit.pos, target) + pace - 1) / pace, uid))
            })
            .collect()
    }

    /// What a device on `target` is worth, in Production: the city our
    /// soldiers take behind it, the units it kills, the people and districts
    /// it breaks, less what it costs us. `None` when the launch is refused or
    /// would hit a city of ours.
    fn final_war_strike_value(
        &self,
        g: &Game,
        pid: usize,
        target: Pos,
        thermonuclear: bool,
    ) -> Option<f64> {
        let radius = g.rules.wmds[if thermonuclear {
            "thermonuclear_device"
        } else {
            "nuclear_device"
        }]
        .blast_radius;
        let frame = g.player_vision_frame(pid);
        let mut value = 0.0;
        for pos in g.wdisk(target, radius) {
            let seen = g.sees(&frame, pos);
            if let Some(city) = g.city_at(pos).map(|cid| &g.cities[&cid]) {
                if city.owner == pid
                    || !g.is_at_war(pid, city.owner) && !g.players[city.owner].is_barbarian
                {
                    return None;
                }
                if g.players[city.owner].is_minor {
                    return None;
                }
                // People and districts lost do not end a war; the city does.
                value += f64::from(city.pop / 2) * if lever(5) { 10.0 } else { 30.0 };
                let standing = f64::from(city.wall_hp) + f64::from(city.hp);
                if standing > 60.0 {
                    let odds = if lever(5) {
                        Self::final_war_taker_odds(g, pid, pos)
                    } else {
                        match Self::final_war_taker_turns(g, pid, pos) {
                            Some(0..=2) => 0.9,
                            Some(3 | 4) => 0.7,
                            Some(5 | 6) => 0.4,
                            Some(7..=10) => 0.2,
                            _ => 0.0,
                        }
                    };
                    let worth = 600.0
                        + f64::from(city.pop) * 40.0
                        + if city.is_capital { 400.0 } else { 0.0 };
                    value += worth * odds;
                }
            }
            if let Some(tile) = g.map.get(pos) {
                let ours = tile
                    .owner_city
                    .and_then(|cid| g.cities.get(&cid))
                    .is_some_and(|city| city.owner == pid);
                if tile.district.is_some() && !tile.pillaged {
                    value += match (ours, lever(5)) {
                        (true, _) => -120.0,
                        (false, true) => 20.0,
                        (false, false) => 60.0,
                    };
                }
            }
            for uid in g.unit_ids_at(pos) {
                let unit = &g.units[uid];
                if unit.owner != pid && !seen {
                    continue;
                }
                let cost = g.rules.units[unit.kind].cost
                    * f64::from(g.blast_damage(unit).min(unit.hp).max(0))
                    / 100.0;
                if unit.owner == pid {
                    value -= cost * 1.2;
                } else if g.players[unit.owner].is_barbarian || g.is_at_war(pid, unit.owner) {
                    value += cost;
                } else {
                    return None;
                }
            }
        }
        Some(value)
    }

    /// The rival city the next device is for: one something of ours can hit
    /// today, still standing, that our nearest [`STRIKE_GROUP`] soldiers reach
    /// soonest. With it, those soldiers.
    pub(super) fn final_war_strike_target(&self, g: &Game, pid: usize) -> Option<(Pos, Vec<u32>)> {
        if Self::final_war_devices(g, pid) == 0 {
            return None;
        }
        let mut choices: Vec<(i32, Pos, Vec<u32>)> = g
            .cities
            .values()
            .filter(|city| {
                final_war_enemy(g, pid, city.owner)
                    && g.players[pid].explored.contains(&city.pos)
                    && city.wall_hp + city.hp > 60
                    && !g.fallout_at(city.pos)
                    && g.wmd_can_reach(pid, city.pos, false)
            })
            .filter_map(|city| {
                let mut near = Self::final_war_takers(g, pid, city.pos);
                near.sort_unstable();
                near.truncate(STRIKE_GROUP);
                let second = near.get(1).or(near.first())?.0;
                (second <= STRIKE_GROUP_TURNS).then(|| {
                    (
                        second,
                        city.pos,
                        near.into_iter().map(|(_, uid)| uid).collect(),
                    )
                })
            })
            .collect();
        choices.sort_unstable();
        // The nearest may stand across water.
        choices.into_iter().take(4).find_map(|(_, pos, group)| {
            group
                .iter()
                .any(|uid| {
                    g.wdist(g.units[uid].pos, pos) <= STRIKE_STAGE
                        || g.route_step(*uid, pos, STRIKE_STAGE).is_some()
                })
                .then_some((pos, group))
        })
    }

    /// Order every launch worth its device. `false` leaves the turn to the
    /// ordinary doctrine, outside a final war.
    pub(in crate::ai::advanced) fn final_war_strikes(&self, g: &mut Game, pid: usize) -> bool {
        if !fights_the_final_war(g, pid) {
            return false;
        }
        for _ in 0..FINAL_WAR_STRIKES_A_TURN {
            if Self::final_war_devices(g, pid) == 0 {
                break;
            }
            let mut seen = BTreeSet::new();
            let best = g
                .legal_actions_within(pid, ActionFamilies::EMPIRE)
                .into_iter()
                .filter_map(|action| {
                    let Action::WmdStrike {
                        target,
                        thermonuclear,
                        ..
                    } = &action
                    else {
                        return None;
                    };
                    if !seen.insert((*target, *thermonuclear)) {
                        return None;
                    }
                    let value = self.final_war_strike_value(g, pid, *target, *thermonuclear)?
                        - if *thermonuclear { 200.0 } else { 0.0 };
                    Some((value, *target, action))
                })
                .max_by(|left, right| {
                    left.0
                        .total_cmp(&right.0)
                        .then_with(|| right.1.cmp(&left.1))
                });
            let Some((value, target, action)) = best else {
                break;
            };
            // A device the treasury cannot carry is better spent than kept,
            // and so is one more than the stockpile holds.
            let stock = Self::final_war_devices(g, pid);
            let floor = if !Self::final_war_treasury_carries(g, pid, 0.0)
                || stock > arsenal::FINAL_WAR_STOCKPILE
            {
                FINAL_WAR_STRIKE_FLOOR * 0.1
            } else if stock == arsenal::FINAL_WAR_STOCKPILE {
                FINAL_WAR_STRIKE_FLOOR * 0.5
            } else {
                FINAL_WAR_STRIKE_FLOOR
            };
            if value < floor || g.apply(pid, &action).is_err() {
                break;
            }
            let struck = g
                .city_at(target)
                .map(|cid| g.cities[&cid].name.clone())
                .unwrap_or_default();
            think!(self.journal(), Military, Decision,
                "A nuclear strike on {struck}";
                "worth {value:.0} Production in the city it opens, the units it kills and the districts it breaks";
                target);
        }
        true
    }
}
