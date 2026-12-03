//! Keep a home interception possible when a small world's spreading founder renews friendship.
//!
//! In the matched four-major Rome loss (seed 20261009730474), China held
//! three of nine Roman cities with two more leaning and three spreaders
//! seen at home on t71. Rome had no faith to recruit, was stronger, and
//! renewed the only pact that barred interception. Five cities flipped by
//! t74. A one-declaration diagnostic instead kept the home majority clear
//! through the old conversion window. Wait for that concrete combination,
//! not just for a rival to found or lead, and honor any pact still in force.

use super::*;

const HOME_DEFENSE_POWER_RATIO: f64 = 1.15;

impl AdvancedAi {
    /// Actual home converts and currently visible charged spreaders. This
    /// means a military option is worth keeping open, not that war is legal.
    pub(in crate::ai::advanced) fn home_faith_defense_window(
        &self,
        g: &Game,
        pid: usize,
        rival: usize,
    ) -> Option<(usize, usize, usize, usize)> {
        if !g.victory_conditions.religious
            || !matches!(
                self.active_victory_target(g),
                Some(VictoryTarget::Science | VictoryTarget::Culture)
            )
            || g.players[pid].religion.is_some()
            || pid == rival
            || !g.has_met(pid, rival)
            || g.same_team(pid, rival)
        {
            return None;
        }
        let founder = g.players.get(rival)?;
        if !founder.alive || founder.is_minor || founder.is_barbarian {
            return None;
        }
        let faith = founder.religion.as_deref()?;
        let living = g
            .players
            .iter()
            .filter(|p| p.alive && !p.is_minor && !p.is_barbarian)
            .count();
        if !(3..=4).contains(&living) || !self.one_war_enemies(g, pid).is_empty() {
            return None;
        }
        let cities = g.player_city_ids(pid);
        if cities.len() < 3 {
            return None;
        }
        let mut converted = 0;
        let mut leaning = 0;
        for cid in &cities {
            let city = &g.cities[cid];
            match g.city_religion(city) {
                Some(religion) if religion == faith => converted += 1,
                // Existing competing worship can recruit without risking
                // a new war. An unaffordable purchase is not permission.
                Some(_) if g.city_has_district_family(city, crate::name!("holy_site")) => {
                    return None
                }
                _ => {
                    let pressure = city.pressure.get(faith).copied().unwrap_or_default();
                    let greatest_other = city
                        .pressure
                        .iter()
                        .filter(|(name, _)| name.as_str() != faith)
                        .map(|(_, pressure)| *pressure)
                        .fold(0.0, f64::max);
                    if pressure > 0.0
                        && pressure >= greatest_other
                        && pressure * 2.0 >= city.atheist_pressure
                    {
                        leaning += 1;
                    }
                }
            }
        }
        if converted * 3 < cities.len()
            || converted * 2 > cities.len()
            || (converted + leaning) * 2 < cities.len()
        {
            return None;
        }
        let power = g.military_power(rival);
        if power <= 0.0
            || g.military_power(pid) < HOME_DEFENSE_POWER_RATIO * power
            || g.players[pid].gold < 25.0
            || !self.treasury_can_carry_a_war(g, pid)
        {
            return None;
        }
        let spreaders: Vec<u32> =
            super::super::religious_interception::visible_home_spreaders(g, pid, rival, faith)
                .into_iter()
                .filter(|id| g.units[id].charges > 0)
                .collect();
        if spreaders.len() < 2 {
            return None;
        }
        // The approach need not place a soldier on a spreader today. On the
        // observed lapse, walking to the threatened cities was preferable to
        // losing the whole prevention window. A distant army is not enough.
        let home_guard = g.player_unit_ids(pid).into_iter().any(|id| {
            let unit = &g.units[&id];
            let spec = &g.rules.units[unit.kind];
            spec.class == "military"
                && spec.is_melee_capable()
                && unit.hp >= 60
                && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
                && spreaders
                    .iter()
                    .any(|spreader| g.wdist_capped(unit.pos, g.units[spreader].pos, 6) <= 6)
        });
        home_guard.then_some((converted, leaning, cities.len(), spreaders.len()))
    }

    /// Use the normal declaration legality. This does not denounce merely
    /// to force an opening, break a pact, or change when we make peace.
    pub(in crate::ai::advanced) fn open_home_faith_defense_window(
        &self,
        g: &mut Game,
        pid: usize,
    ) -> bool {
        if !g.victory_conditions.religious || g.players[pid].religion.is_some() {
            return false;
        }
        let mut candidates: Vec<_> = g
            .players
            .iter()
            .filter(|rival| {
                !g.are_friends(pid, rival.id) && g.alliance_with(pid, rival.id).is_none()
            })
            .filter_map(|rival| {
                self.home_faith_defense_window(g, pid, rival.id)
                    .map(|window| (rival.id, window))
            })
            .collect();
        candidates.sort_by_key(|(rival, (held, leaning, _, spreaders))| {
            (std::cmp::Reverse((*held, *leaning, *spreaders)), *rival)
        });
        for (rival, (converted, leaning, cities, spreaders)) in candidates {
            let Some(opening) = self.faith_war_opening(g, pid, rival) else {
                continue;
            };
            if g.apply(pid, &opening).is_ok() {
                think!(self.journal(), Military, Decision,
                       "Opening a home faith defense against {}", g.players[rival].civ;
                       "their faith holds {converted} of {cities} cities and {leaning} more lean that way. We can contest {spreaders} visible spreaders before our majority flips");
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn threatened_friendship() -> (Game, AdvancedAi, [u32; 2]) {
        let mut g = Game::new_full(4, 42, 27, 987, 250, 0, false);
        for unit in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(unit);
        }
        g.barb_camps.clear();
        g.barb_naval_camps.clear();
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
        }
        g.current = 0;
        g.turn = 71;
        g.players[0].gold = 100.0;
        g.players[0].met.insert(1);
        g.players[1].met.insert(0);
        g.players[1].religion = Some("Buddhism".into());
        g.place_city(1, (5, 12), None);
        let faith = "Buddhism".to_string();
        for (i, pos) in [(10, 12), (15, 12), (10, 17), (15, 17), (20, 12), (20, 17)]
            .into_iter()
            .enumerate()
        {
            let cid = g.place_city(0, pos, None);
            let city = g.cities.get_mut(&cid).unwrap();
            city.pop = 7;
            city.atheist_pressure = 100.0;
            if i < 3 {
                city.pressure
                    .insert(faith.clone(), if i < 2 { 300.0 } else { 60.0 });
            }
        }
        g.spawn_test_unit("warrior", 1, (6, 12));
        g.spawn_test_unit("man_at_arms", 0, (10, 12));
        let spreaders = [(9, 12), (11, 12)].map(|pos| {
            let id = g.spawn_test_unit("missionary", 1, pos);
            let unit = g.units.get_mut(&id).unwrap();
            unit.religion = Some(faith.clone());
            unit.charges = 2;
            id
        });
        (g, AdvancedAi::targeting(VictoryTarget::Science), spreaders)
    }

    #[test]
    fn acts_in_the_open_window_without_breaking_an_existing_friendship() {
        let (g, ai, _) = threatened_friendship();
        assert_eq!(ai.home_faith_defense_window(&g, 0, 1), Some((2, 1, 6, 2)));
        let mut protected = g.clone();
        protected.players[0].friends_until.insert(1, 100);
        protected.players[1].friends_until.insert(0, 100);
        assert!(!ai.open_home_faith_defense_window(&mut protected, 0));
        assert!(!protected.is_at_war(0, 1));
        let mut available = g;
        assert!(ai.open_home_faith_defense_window(&mut available, 0));
        assert!(available.is_at_war(0, 1));
    }

    #[test]
    fn a_mere_founder_or_an_exhausted_spreader_does_not_hold_a_friendship() {
        let (mut g, ai, spreaders) = threatened_friendship();
        g.units.get_mut(&spreaders[0]).unwrap().charges = 0;
        assert!(ai.home_faith_defense_window(&g, 0, 1).is_none());
        g.units.get_mut(&spreaders[0]).unwrap().charges = 2;
        for cid in g.player_city_ids(0) {
            g.cities.get_mut(&cid).unwrap().pressure.clear();
        }
        assert!(ai.home_faith_defense_window(&g, 0, 1).is_none());
    }
}
