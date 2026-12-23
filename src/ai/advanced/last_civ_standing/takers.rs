//! Walking in behind the blast: every rival city a strike or a siege has
//! emptied calls the nearest soldiers that can take it, wherever the campaign
//! is pointed.

use super::*;

/// Soldiers sent to one opened city.
const TAKERS_PER_CITY: usize = 2;

/// Turns of marching past which a soldier is left to the campaign. Ground
/// zero stays poisoned, and a City Center under fallout does not heal, for
/// ten turns at least.
const TAKER_TURNS: i32 = 8;

impl AdvancedAi {
    /// Rival cities standing open: no walls, and no health left worth a blow.
    /// Known because we see the city or because the blast that opened it was
    /// seen around the world.
    fn final_war_open_cities(g: &Game, pid: usize) -> Vec<(u32, Pos)> {
        let frame = g.player_vision_frame(pid);
        g.cities
            .values()
            .filter(|city| {
                final_war_enemy(g, pid, city.owner)
                    && g.is_at_war(pid, city.owner)
                    && city.wall_hp <= 0
                    && city.hp <= 20
                    && (g.sees(&frame, city.pos) || g.fallout_at(city.pos))
            })
            .map(|city| (city.id, city.pos))
            .collect()
    }

    /// Whether `uid` is a soldier fit to walk into a city.
    fn final_war_can_take(g: &Game, pid: usize, uid: u32) -> bool {
        let unit = &g.units[&uid];
        let spec = &g.rules.units[unit.kind];
        unit.owner == pid
            && spec.class == "military"
            && spec.is_melee_capable()
            && unit.moves_left > 0.0
            && (unit.hp > 50 || g.fallout_damage(unit) == 0)
    }

    /// Send the nearest soldiers into every open city. Returns the units that
    /// took their orders here.
    pub(in crate::ai::advanced) fn final_war_walk_in(
        &mut self,
        g: &mut Game,
        pid: usize,
        claimed: &BTreeSet<u32>,
    ) -> BTreeSet<u32> {
        let mut ordered = BTreeSet::new();
        if !fights_the_final_war(g, pid) || std::env::var("FW_OFF").is_ok_and(|v| v.contains("takers")) {
            return ordered;
        }
        let open = Self::final_war_open_cities(g, pid);
        if open.is_empty() {
            return ordered;
        }
        let mut pairs: Vec<(i32, i32, u32, u32, Pos)> = Vec::new();
        for uid in g.player_unit_ids(pid) {
            if claimed.contains(&uid) || !Self::final_war_can_take(g, pid, uid) {
                continue;
            }
            let unit = &g.units[&uid];
            let spec = &g.rules.units[unit.kind];
            let pace = (spec.moves as i32).max(1);
            for (cid, pos) in &open {
                let gap = g.wdist(unit.pos, *pos);
                let turns = (gap + pace - 1) / pace;
                if turns <= TAKER_TURNS {
                    pairs.push((turns, gap, uid, *cid, *pos));
                }
            }
        }
        pairs.sort_unstable();
        let mut sent: BTreeMap<u32, usize> = BTreeMap::new();
        for (turns, _, uid, cid, pos) in pairs {
            if ordered.contains(&uid) || sent.get(&cid).copied().unwrap_or(0) >= TAKERS_PER_CITY {
                continue;
            }
            if g.cities.get(&cid).is_none_or(|city| city.owner == pid) {
                continue;
            }
            if self.final_war_march_in(g, pid, uid, cid, pos) {
                ordered.insert(uid);
                *sent.entry(cid).or_default() += 1;
                if g.cities.get(&cid).is_some_and(|city| city.owner == pid) {
                    self.force_groups_dirty = true;
                }
                let kind = g.units.get(&uid).map(|unit| unit.kind);
                think!(self.journal(), Military, Decision,
                    "{} goes for {}", kind.map_or("The taker".to_string(), |k| plain_name(k.as_str())), g.cities[&cid].name;
                    "its walls and garrison are gone and we are {turns} turns out";
                    pos);
            }
        }
        ordered
    }

    /// One soldier's turn toward an open city: in, if it can get there, and
    /// otherwise as near as it can stand without dying of the fallout.
    fn final_war_march_in(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        cid: u32,
        target: Pos,
    ) -> bool {
        let mut acted = false;
        for _ in 0..12 {
            let Some(unit) = g.units.get(&uid) else {
                return true;
            };
            if unit.moves_left <= 0.0 || g.cities.get(&cid).is_none_or(|city| city.owner == pid) {
                break;
            }
            let here = unit.pos;
            if g.wdist(here, target) <= 1 {
                let entered = g.can_move(uid, target)
                    && g.apply(pid, &Action::Move { unit: uid, to: target }).is_ok()
                    || g.units.get(&uid).is_some_and(|unit| unit.attacks_left > 0)
                        && g.apply(pid, &Action::Attack { unit: uid, target }).is_ok();
                acted |= entered;
                if !entered || g.units.get(&uid).is_none_or(|unit| unit.pos == target) {
                    break;
                }
                continue;
            }
            // Fallout takes half a soldier's health a turn, so it is crossed
            // in one: a soldier that would end the turn in it waits outside
            // until it can reach the city in the turn it enters.
            let left = unit.moves_left as i32;
            let hurt = g.fallout_damage(unit);
            if hurt > 0
                && !g.fallout_at(here)
                && g.nbrs(here).into_iter().any(|pos| {
                    g.fallout_at(pos) && g.wdist(pos, target) < g.wdist(here, target)
                })
                && g.wdist(here, target) > left
                && unit.hp <= 2 * hurt
                && left < unit_pace(g, uid)
            {
                break;
            }
            if !self.base.step_toward(g, pid, uid, target) {
                break;
            }
            acted = true;
        }
        acted
    }
}

fn unit_pace(g: &Game, uid: u32) -> i32 {
    g.rules.units[g.units[&uid].kind].moves as i32
}

fn plain_name(kind: &str) -> String {
    let words = kind.replace('_', " ");
    let mut letters = words.chars();
    letters
        .next()
        .map(|first| first.to_uppercase().collect::<String>() + letters.as_str())
        .unwrap_or_default()
}
