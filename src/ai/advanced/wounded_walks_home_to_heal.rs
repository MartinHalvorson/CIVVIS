//! `wounded-walks-home-to-heal`: a wounded land unit whose best safe tile in
//! reach heals slowly walks toward the nearest own city when the trip plus the
//! faster heal there beats waiting where it stands.
//!
//! **Why (bench Lv 8, 2026-12-11).** `rotate_wounded` picks the heal stand
//! from the tiles the unit can reach *this turn*, ranked by
//! `Game::unit_heal_rate_at`. Beside a rival city every one of those tiles is
//! rival territory, which heals 5 a turn, so a unit pulled off a siege sat
//! "holding position to heal" three tiles from the walls for a dozen turns
//! and was killed by whatever walked out of the fog. In
//! civvis-t11-20261211T012921Z heavy chariots healed 12→37 at (12, 13) beside
//! Patna (t68-76), 12→32 at (1, 15) (t98-103) and 6→26 at (7, 17)
//! (t123-128), each at +5 a turn and each killed where it stood; in
//! civvis-t11-20261211T035030Z one healed 27→42 at (6, 17) before a tank
//! took it at t121. Over the three reviewed games 26-30 military units died
//! at or below 45 hp at the start of the turn they died.
//!
//! **What the gene does.** When the unit is wounded, out of danger enough to
//! have a safe tile, and the best safe tile in reach heals `r_here`, it
//! prices each own city: `turns` to walk there at its full moves plus the
//! turns to heal back to `RETURN_HP` at the city's rate, against the turns at
//! `r_here`. If some city wins, the unit takes the safe land tile in reach
//! nearest that city (strictly nearer than where it stands), instead of the
//! slow heal stand. A walk spends the turn's heal, so the comparison already
//! charges for it; once friendly ground is in reach the ordinary ranking
//! picks it and the unit stops walking. Off, nothing changes.

use super::battle_planner::RETURN_HP;
use super::*;

/// The walk home a wounded unit should take instead of its slow heal stand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct HomeHeal {
    /// The safe tile in reach this turn, one step of the walk.
    pub stand: Pos,
    /// The own city the unit walks toward.
    pub city: Pos,
    /// The best heal rate among the safe tiles in reach.
    pub here_rate: i32,
    /// The heal rate standing in that city.
    pub home_rate: i32,
    /// Turns to reach the city at the unit's full moves.
    pub walk_turns: i32,
}

fn turns_to_heal(deficit: i32, rate: i32) -> i32 {
    if rate <= 0 {
        i32::MAX / 4
    } else {
        (deficit + rate - 1) / rate
    }
}

impl AdvancedAi {
    /// Where a wounded land unit should step to reach faster healing, given
    /// `safe`, the zero-danger tiles in reach as `(-heal rate, distance,
    /// tile)` sorted best first. `None` with the gene off, for a ship or a
    /// plane, when nothing in reach is safe, or when no own city's heal pays
    /// for the walk. See the module.
    pub(super) fn wounded_walks_home(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        safe: &[(i32, i32, Pos)],
    ) -> Option<HomeHeal> {
        if !self.wounded_walks_home_to_heal {
            return None;
        }
        let unit = g.units.get(&uid)?;
        let spec = &g.rules.units[unit.kind];
        let afloat = g.map.get(unit.pos).is_some_and(|t| g.rules.is_water(t));
        if matches!(spec.domain.as_deref(), Some("sea") | Some("air")) || afloat {
            return None;
        }
        let deficit = RETURN_HP() - unit.hp;
        if deficit <= 0 {
            return None;
        }
        let here_rate = -safe.first()?.0;
        let stay = turns_to_heal(deficit, here_rate);
        let moves = g.unit_max_moves(uid).max(1.0);
        let (_cost, city, home_rate, walk_turns) = g
            .cities
            .values()
            .filter(|city| city.owner == pid)
            .filter_map(|city| {
                let home_rate = g.unit_heal_rate_at(uid, city.pos);
                if home_rate <= here_rate {
                    return None;
                }
                let dist = g.wdist(unit.pos, city.pos);
                let walk_turns = (f64::from(dist) / moves).ceil() as i32;
                let cost = walk_turns + turns_to_heal(deficit, home_rate);
                (cost < stay).then_some((cost, city.pos, home_rate, walk_turns))
            })
            .min_by_key(|&(cost, city, _, _)| (cost, g.wdist(unit.pos, city), city))?;
        let now = g.wdist(unit.pos, city);
        let stand = safe
            .iter()
            .filter(|&&(_, _, tile)| {
                g.map
                    .get(tile)
                    .is_some_and(|t| g.rules.is_passable(t) && !g.rules.is_water(t))
                    && g.wdist(tile, city) < now
            })
            .min_by_key(|&&(neg_rate, dist, tile)| (g.wdist(tile, city), neg_rate, dist, tile))
            .map(|&(_, _, tile)| tile)?;
        Some(HomeHeal {
            stand,
            city,
            here_rate,
            home_rate,
            walk_turns,
        })
    }

    /// Prevent wounded embarked land units and non-explorer combat ships from
    /// freezing forever on zero-heal neutral/hostile water
    /// (`plays_planning_rules`). When every safe tile in 1-turn reach heals 0,
    /// step toward the nearest reachable friendly water (for ships) or own city
    /// / explored passable shore (for embarked land units) that actually heals.
    pub(super) fn wounded_leaves_zero_heal_water(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        safe: &[(i32, i32, Pos)],
    ) -> Option<HomeHeal> {
        if !self.plays_planning_rules() || self.base.minor || self.base.barb {
            return None;
        }
        let unit = g.units.get(&uid)?;
        let spec = &g.rules.units[unit.kind];
        if spec.domain.as_deref() == Some("air") {
            return None;
        }
        let on_water = g.map.get(unit.pos).is_some_and(|t| g.rules.is_water(t));
        if !on_water {
            return None;
        }
        let deficit = RETURN_HP() - unit.hp;
        if deficit <= 0 {
            return None;
        }
        let here_rate = -safe.first()?.0;
        if here_rate > 0 {
            return None;
        }
        let sea = spec.domain.as_deref() == Some("sea");
        let moves = g.unit_max_moves(uid).max(1.0);
        let mut best: Option<(i32, i32, Pos, i32, i32)> = None;
        let mut consider = |dest: Pos| {
            let rate = g.unit_heal_rate_at(uid, dest);
            if rate <= 0 {
                return;
            }
            let dist = g.wdist(unit.pos, dest);
            let walk_turns = (f64::from(dist) / moves).ceil() as i32;
            let cost = walk_turns + turns_to_heal(deficit, rate);
            let better = best.is_none_or(|(old_cost, old_dist, old_dest, _, _)| {
                (cost, dist, dest) < (old_cost, old_dist, old_dest)
            });
            if better {
                best = Some((cost, dist, dest, rate, walk_turns));
            }
        };

        if sea {
            for city in g.cities.values().filter(|c| c.owner == pid) {
                for &pos in &city.owned_tiles {
                    if g.map
                        .get(pos)
                        .is_some_and(|t| g.rules.is_water(t) && g.rules.is_passable(t))
                    {
                        consider(pos);
                    }
                }
            }
        } else {
            for city in g.cities.values().filter(|c| c.owner == pid) {
                consider(city.pos);
            }
            for pos in g.wdisk(unit.pos, 10) {
                if !g.players[pid].explored.contains(&pos) {
                    continue;
                }
                let Some(tile) = g.map.get(pos) else {
                    continue;
                };
                if !g.rules.is_passable(tile) || g.rules.is_water(tile) {
                    continue;
                }
                if g.unit_ids_at(pos)
                    .iter()
                    .any(|other| g.units.get(other).is_some_and(|u| u.owner != pid))
                {
                    continue;
                }
                consider(pos);
            }
        }

        let (_, now, dest, home_rate, walk_turns) = best?;
        let stand = safe
            .iter()
            .filter(|&&(_, _, tile)| {
                g.wdist(tile, dest) < now
                    && g.map
                        .get(tile)
                        .is_some_and(|t| g.rules.is_passable(t) && (!sea || g.rules.is_water(t)))
            })
            .min_by_key(|&&(neg_rate, dist, tile)| (g.wdist(tile, dest), neg_rate, dist, tile))
            .map(|&(_, _, tile)| tile)?;
        Some(HomeHeal {
            stand,
            city: dest,
            here_rate,
            home_rate,
            walk_turns,
        })
    }

    /// Fallback for a wounded embarked recon unit stranded mid-ocean with no
    /// explored healing land in reach: sail on instead of fortifying forever at
    /// 0 healing per turn.
    pub(super) fn wounded_embarked_recon_sails_on(
        &self,
        g: &Game,
        uid: u32,
        safe: &[(i32, i32, Pos)],
    ) -> bool {
        if !self.plays_planning_rules() || self.base.minor || self.base.barb {
            return false;
        }
        let Some(unit) = g.units.get(&uid) else {
            return false;
        };
        let spec = &g.rules.units[unit.kind];
        spec.domain.as_deref() != Some("sea")
            && spec.domain.as_deref() != Some("air")
            && spec.promotion_class == "recon"
            && g.map.get(unit.pos).is_some_and(|t| g.rules.is_water(t))
            && safe.first().is_some_and(|&(neg_rate, _, _)| -neg_rate <= 0)
    }
}

#[cfg(test)]
mod tests;
