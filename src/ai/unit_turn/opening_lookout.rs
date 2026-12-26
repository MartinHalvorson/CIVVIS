//! In a Slinger opening the Warrior has to scout until the first Settler.

use super::*;

impl BasicAi {
    /// On turn four of civvis-20261224T012700Z the Warrior went back
    /// into the woods at (16,25). Next turn it returned to (17,24).
    /// Neither move revealed a tile. The plain directly north had five
    /// unseen tiles in sight range. Take a local look before a detour
    /// like that. Leave the longer exploration goal in place.
    pub(super) fn opening_lookout(&self, g: &Game, pid: usize, uid: u32, goal: Pos) -> Option<Pos> {
        if !self.opening_ranged_support || g.turn > 20 || !g.players[pid].is_major() {
            return None;
        }
        let unit = g.units.get(&uid)?;
        let here = unit.pos;
        let history = &self.unit_motion.get(&uid)?.tiles;
        let explored = &g.players[pid].explored;
        if history.back() != Some(&here)
            || history.len() < 2
            || unit.hp < 85
            || unit.linked_to.is_some()
            || g.rules.units[unit.kind].promotion_class != "melee"
            || g.is_embarked(unit)
            || explored.contains(&goal)
            || !advanced::AdvancedAi::early_archers_window_open(g, pid)
        {
            return None;
        }
        let recent = |at| history.iter().rev().take(4).any(|&p| p == at);
        let distance = g.wdist(here, goal);
        // Do not replace a new step toward the goal. When a bay or ridge
        // blocks every direct step, check where the route actually starts.
        let neighbors = g.nbrs(here);
        if distance <= 1 || !neighbors.iter().copied().any(recent) {
            return None;
        }
        let mut advances = false;
        for &at in &neighbors {
            if g.wdist(at, goal) < distance && g.can_move(uid, at) {
                if !recent(at) {
                    return None;
                }
                advances = true;
            }
        }
        if !advances && !recent(g.route_step(uid, goal, 0)?) {
            return None;
        }
        let cities = g.player_city_ids(pid);
        let [cid] = cities.as_slice() else {
            return None;
        };
        let home = g.cities[cid].pos;
        if g.wdist(home, here) > 6
            || g.players.iter().any(|p| {
                p.id != pid
                    && p.alive
                    && !p.is_barbarian
                    && !p.is_free_city
                    && g.is_at_war(pid, p.id)
            })
            || g.player_unit_ids(pid).into_iter().any(|id| {
                let other = &g.units[&id];
                other.kind == "settler"
                    || g.rules.units[other.kind].promotion_class == "recon"
                    || (other.pos == here && g.rules.units[other.kind].class == "civilian")
            })
        {
            return None;
        }
        let threats = self.enemy_attack_envelopes_for_disk(g, pid, here, 1);
        if Self::anything_can_reach(g, pid, here, &threats) {
            return None;
        }
        neighbors
            .into_iter()
            .filter_map(|at| {
                if recent(at) || !explored.contains(&at) || g.wdist(home, at) > 6 {
                    return None;
                }
                let tile = g.map.get(at)?;
                if g.rules.is_water(tile)
                    || !g.can_move(uid, at)
                    || Self::anything_can_reach(g, pid, at, &threats)
                {
                    return None;
                }
                // Use the fog count and the known vantage. Even the elevation of
                // a hidden destination must not tell us where to look.
                let gain = Self::frontier_reveal_value(g, pid, uid, at);
                (gain >= 3).then_some((gain, tile.hills, std::cmp::Reverse(g.wdist(at, goal)), at))
            })
            .max()
            .map(|(_, _, _, at)| at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const HOME: Pos = (12, 5);
    const HERE: Pos = (12, 8);
    const BACK: Pos = (11, 8);
    const GOAL: Pos = (8, 8);

    fn opening() -> (Game, BasicAi, u32) {
        let mut g = Game::new_full(
            2,
            32,
            20,
            crate::rng::fixture_seed("LOOKOUT", 1773),
            250,
            0,
            true,
        );
        for id in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(id);
        }
        g.barb_camps.clear();
        g.map.clear_rivers();
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.hills = false;
            tile.feature = None;
            tile.improvement = None;
            tile.resource = None;
        }
        g.current = 0;
        g.turn = 4;
        g.place_city(0, HOME, None);
        g.place_city(1, (20, 10), None);
        let uid = g.spawn_test_unit("warrior", 0, HERE);
        let known: Vec<_> = [HERE, BACK, HOME]
            .into_iter()
            .flat_map(|p| g.wdisk(p, 2))
            .collect();
        g.players[0].explored.clear();
        g.players[0].explored.extend(known);
        let mut ai = BasicAi::new();
        ai.opening_ranged_support = true;
        ai.enable_explore_commit();
        ai.unit_motion
            .entry(uid)
            .or_default()
            .tiles
            .extend([BACK, HERE]);
        ai.explore_goal.borrow_mut().insert(uid, (GOAL, 3));
        (g, ai, uid)
    }

    #[test]
    fn a_warrior_scouts_before_walking_back_over_its_own_tracks() {
        let (mut g, ai, uid) = opening();
        assert_eq!(ai.exploration_goal(&g, 0, uid, false), Some(GOAL));
        let before = g.players[0].explored.clone();
        assert!(ai.explore_step(&mut g, 0, uid));
        let destination = g.units[&uid].pos;
        assert_ne!(destination, BACK);
        assert!(before.contains(&destination));
        let revealed = g
            .unit_visible_tiles(uid)
            .iter()
            .filter(|at| !before.contains(at))
            .count();
        assert!(revealed >= 3);
        assert_eq!(ai.explore_goal.borrow()[&uid], (GOAL, 3));
    }

    #[test]
    fn the_local_look_requires_a_retrace_and_an_unexplored_view() {
        let (mut g, mut ai, uid) = opening();
        let choose = |ai: &BasicAi, g: &Game| ai.opening_lookout(g, 0, uid, GOAL);
        assert!(choose(&ai, &g).is_some());
        ai.unit_motion.get_mut(&uid).unwrap().tiles.pop_front();
        assert_eq!(choose(&ai, &g), None);
        ai.unit_motion.get_mut(&uid).unwrap().tiles.push_front(BACK);
        assert_eq!(ai.opening_lookout(&g, 0, uid, (16, 8)), None);
        g.players[0].explored.extend(g.map.tiles.keys().copied());
        g.players[0].explored.remove(&GOAL);
        assert_eq!(choose(&ai, &g), None);
    }

    #[test]
    fn scouting_respects_other_openings_and_the_first_settler() {
        let (g, ai, uid) = opening();
        for reason in [
            "off", "late", "wounded", "scout", "settler", "builder", "war", "danger",
        ] {
            let (mut ai, mut g) = (ai.clone(), g.clone());
            match reason {
                "off" => ai.opening_ranged_support = false,
                "late" => g.turn = 21,
                "wounded" => g.units.get_mut(&uid).unwrap().hp = 60,
                "scout" => {
                    g.spawn_test_unit("scout", 0, HOME);
                }
                "settler" => {
                    g.spawn_test_unit("settler", 0, HOME);
                }
                "builder" => {
                    g.spawn_test_unit("builder", 0, HERE);
                }
                "war" => {
                    g.at_war.insert((0, 1));
                }
                "danger" => {
                    let barb = g.barb_pid.unwrap();
                    g.spawn_test_unit("warrior", barb, (13, 8));
                }
                _ => unreachable!(),
            }
            assert_eq!(ai.opening_lookout(&g, 0, uid, GOAL), None, "{reason}");
        }
    }
}
