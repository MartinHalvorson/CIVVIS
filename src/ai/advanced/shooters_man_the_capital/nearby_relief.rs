//! One spare shooter can cover both towns. On the Mapuche seat 071536Z,
//! three Archers spent turns 47–51 at the capital while Pewen Mapu, four
//! tiles away, lost its walls. None was closer to that town than to home.
//! A shot from the intervening ground need not leave the capital exposed.

use super::*;

impl AdvancedAi {
    /// Keep two shooters in or beside an undamaged capital. Only consider
    /// the spare if a second city is actually taking fire. Leave the siege
    /// response and the closer city's ordinary relief post to the caller.
    pub(super) fn cover_nearby_front(
        &mut self,
        g: &mut Game,
        pid: usize,
        reading: &ManReading,
        called: &[u32],
    ) -> Option<u32> {
        let home = reading.home;
        if !reading.war || reading.engines != 0 || called.len() < 3 {
            return None;
        }
        let capital = &g.cities[&g.city_at(home)?];
        if capital.hp < CITY_MAX_HP() || capital.wall_hp < g.city_max_wall_hp(capital) {
            return None;
        }
        let nearby = called
            .iter()
            .filter(|id| g.wdist(g.units[id].pos, home) <= 1)
            .count();
        if nearby < 2 {
            return None;
        }
        let towns: Vec<_> = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|cid| {
                let c = &g.cities[cid];
                c.pos != home
                    && g.wdist(c.pos, home) <= 5
                    && (c.hp < CITY_MAX_HP() || c.wall_hp < g.city_max_wall_hp(c))
            })
            .collect();
        if towns.is_empty() {
            return None;
        }
        let mut targets = Vec::new();
        for enemy in g.units.values() {
            if enemy.owner == pid
                || enemy.hp <= 0
                || !g.is_at_war(pid, enemy.owner)
                || !Self::man_soldier(g, enemy)
                || !self.battlefront_unit_visible(g, pid, enemy.id)
            {
                continue;
            }
            let at = enemy.pos;
            let distance = g.wdist(at, home);
            if distance > MAN_PARTY_TILES {
                continue;
            }
            let town = towns
                .iter()
                .copied()
                .find(|cid| g.wdist(at, g.cities[cid].pos) <= 2);
            // A party on our own doorstep keeps the watch. At three tiles
            // distinguish a unit fighting the other town from a new front.
            if distance <= 2 || (distance == 3 && town.is_none()) {
                return None;
            }
            if let Some(cid) = town {
                if g.city_at(at).is_none() {
                    targets.push((cid, at));
                }
            }
        }
        if targets.is_empty() {
            return None;
        }
        let mut field = None;
        let mut best = None;
        for &uid in called {
            let unit = &g.units[&uid];
            let from = unit.pos;
            let distance = g.wdist(from, home);
            if from == home
                || (distance <= 1 && nearby == 2)
                || distance > MAN_STAND_TILES()
                || unit.moves_left <= 0.0
                || unit.attacks_left == 0
                || self.centre_keeper_shot(g, pid, uid).is_some()
            {
                continue;
            }
            let reach = g.unit_attack_range(uid);
            for (stand, left) in g.approach_arrivals(uid) {
                if left <= 0.0
                    || !Self::man_dry(g, stand)
                    || g.city_at(stand).is_some()
                    || g.wdist(stand, home) > MAN_STAND_TILES()
                    || targets.iter().any(|&(_, at)| g.wdist(stand, at) <= 1)
                {
                    continue;
                }
                let Some(&(cid, _)) = targets.iter().find(|&&(cid, at)| {
                    let post = g.cities[&cid].pos;
                    g.wdist(stand, post) < g.wdist(home, post)
                        && g.wdist(stand, at) <= reach
                        && g.unit_has_line_of_sight_from(uid, stand, at)
                }) else {
                    continue;
                };
                let danger = field
                    .get_or_insert_with(|| self.danger_field(g, pid, true))
                    .upper_danger(stand, uid);
                if danger >= f64::from(unit.hp) {
                    continue;
                }
                let candidate = (
                    (danger * 10.0).round() as i64,
                    g.wdist(stand, home),
                    g.wdist(from, stand),
                    uid,
                    cid,
                    stand,
                );
                if best.is_none_or(|old| candidate < old) {
                    best = Some(candidate);
                }
            }
        }
        let (_, _, _, uid, cid, stand) = best?;
        g.apply(
            pid,
            &Action::MoveTo {
                unit: uid,
                to: stand,
            },
        )
        .ok()?;
        self.force_groups_dirty = true;
        let post = g.cities[&cid].pos;
        think!(self.journal(), Military, Decision,
            "A spare shooter covers {}", g.cities[&cid].name;
            "shooters-man-the-capital: two defenders stay by the capital and the third can reach a firing position covering both cities";
            stand);
        self.man_fire(
            g,
            pid,
            uid,
            &ManReading {
                home: post,
                ..reading.clone()
            },
        );
        self.man_hold(g, pid, uid);
        Some(uid)
    }
}

#[cfg(test)]
mod tests;
