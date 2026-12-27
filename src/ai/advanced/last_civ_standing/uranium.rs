//! The final war's uranium: every device costs some, so it is dug wherever it
//! lies, and nothing but the bomb may burn it.

use super::*;

/// What the bomb is made of.
fn uranium() -> Name {
    crate::name!("uranium")
}

/// Uranium a turn that must be left over, beyond what a unit burns, before
/// the unit is built: one deposit's worth goes to devices.
#[allow(non_snake_case)]
#[inline(always)]
fn URANIUM_FOR_DEVICES() -> f64 { crate::ai::knobs::f(1794, 3.0) }

impl AdvancedAi {
    /// Whether the final war refuses `item` its uranium. A Giant Death Robot
    /// burns three a turn, all that one deposit yields, and with it the seat
    /// never starts another device: strikes stopped at 18 of one world's
    /// strongest empire 90 turns in, and at 7 of another's, with one to seven
    /// robots standing and the stock at nothing for the next 200.
    pub(in crate::ai::advanced) fn final_war_keeps_the_uranium(
        &self,
        g: &Game,
        pid: usize,
        item: &Item,
    ) -> bool {
        if !fights_the_final_war(g, pid) {
            return false;
        }
        let (Item::Unit { unit } | Item::Formation { unit, .. }) = item else {
            return false;
        };
        let spec = &g.rules.units[*unit];
        // A submarine is a launcher, and a few launch every device there is:
        // one world's seat without uranium kept twelve and never held a bomb.
        if spec.wmd_capable && spec.domain.as_deref() == Some("sea") {
            let boats = g
                .player_unit_ids(pid)
                .into_iter()
                .filter(|uid| g.units[uid].kind == *unit)
                .count();
            return boats >= arsenal::FINAL_WAR_CARRIERS()
                || g.strategic_resource_rate(pid, "uranium") <= 0.0
                    && g.strategic_stockpile(pid, uranium()) < 5.0
                    && Self::final_war_devices(g, pid) == 0;
        }
        if spec.requires_resource.as_deref() != Some("uranium")
            || *unit == "giant_death_robot" && Self::final_war_wants_a_robot(g, pid)
        {
            return false;
        }
        let burned: f64 = g
            .player_unit_ids(pid)
            .into_iter()
            .map(|uid| &g.rules.units[g.units[&uid].kind])
            .filter(|held| held.requires_resource.as_deref() == Some("uranium"))
            .map(|held| held.resource_maintenance)
            .sum();
        g.strategic_resource_rate(pid, "uranium") - burned - spec.resource_maintenance
            < URANIUM_FOR_DEVICES()
    }

    /// Scrap the robots that eat the bomb: with the stock empty and less than
    /// [`URANIUM_FOR_DEVICES`] a turn left over, the weakest goes until some
    /// is.
    pub(in crate::ai::advanced) fn final_war_scraps_the_robots(&self, g: &mut Game, pid: usize) {
        if !fights_the_final_war(g, pid)
            || !g.players[pid]
                .science_projects
                .contains("manhattan_project")
            || g.strategic_stockpile(pid, uranium()) >= 5.0
        {
            return;
        }
        let income = g.strategic_resource_rate(pid, "uranium");
        if income <= 0.0 {
            return;
        }
        let mut robots: Vec<(i32, u32, f64)> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter_map(|uid| {
                let unit = &g.units[&uid];
                let spec = &g.rules.units[unit.kind];
                (spec.requires_resource.as_deref() == Some("uranium")
                    && spec.resource_maintenance > 0.0)
                    .then_some((unit.hp, uid, spec.resource_maintenance))
            })
            .collect();
        robots.sort_by_shared(|left, right| left.0.cmp(&right.0).then(left.1.cmp(&right.1)));
        let mut burned: f64 = robots.iter().map(|(_, _, burn)| burn).sum();
        // The best of them has a city to jump to.
        let best = robots
            .iter()
            .rposition(|(_, uid, _)| g.units[uid].kind == "giant_death_robot");
        if let Some(best) = best.filter(|_| !Self::final_war_sealed_cities(g, pid).is_empty()) {
            robots.remove(best);
        }
        for (_, uid, burn) in robots {
            if income - burned >= URANIUM_FOR_DEVICES() {
                break;
            }
            if g.apply(pid, &Action::DisbandUnit { unit: uid }).is_ok() {
                burned -= burn;
                think!(self.journal(), Military, Decision,
                    "Scrapping a Giant Death Robot for its uranium";
                    "it burns {burn:.0} a turn of the {income:.0} we dig, and a nuclear device opens a city");
            }
        }
    }

    /// Uranium under our own ground that no working mine digs, and whether
    /// the mine is there and only has to be repaired.
    fn final_war_uranium_jobs(g: &Game, pid: usize) -> Vec<(Pos, bool)> {
        if !g.resource_visible_to(pid, uranium()) {
            return Vec::new();
        }
        let mine = crate::name!("mine");
        let mut jobs = Vec::new();
        for cid in g.player_city_ids(pid) {
            for pos in &g.cities[&cid].owned_tiles {
                let Some(tile) = g.map.get(*pos) else {
                    continue;
                };
                if tile.resource != Some(uranium()) || tile.district.is_some() || g.fallout_at(*pos)
                {
                    continue;
                }
                if tile.improvement == Some(mine) {
                    if tile.pillaged {
                        jobs.push((*pos, true));
                    }
                } else if !g
                    .valid_improvements_among(pid, *pos, Some(&[mine]))
                    .is_empty()
                {
                    jobs.push((*pos, false));
                }
            }
        }
        jobs.sort_unstable();
        jobs
    }

    /// The city that trains the Builder our uranium waits for: the nearest to
    /// the first deposit that has no Builder of ours, standing or coming.
    pub(super) fn final_war_builder_city(g: &Game, pid: usize) -> Option<u32> {
        let jobs = Self::final_war_uranium_jobs(g, pid);
        let builder = crate::name!("builder");
        let cities = g.player_city_ids(pid);
        let hands = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| g.units[uid].kind == builder)
            .count();
        if jobs.len() <= hands {
            return None;
        }
        let (pos, _) = jobs[0];
        cities
            .into_iter()
            .filter(|cid| !g.fallout_at(g.cities[cid].pos))
            .min_by_key(|cid| (g.wdist(g.cities[cid].pos, pos), *cid))
    }

    /// A Builder goes to the uranium first. `None` leaves it to its ordinary
    /// work.
    pub(in crate::ai::advanced) fn final_war_builder_step(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
    ) -> Option<bool> {
        if !fights_the_final_war(g, pid) {
            return None;
        }
        let here = g.units[&uid].pos;
        let mut jobs = Self::final_war_uranium_jobs(g, pid);
        jobs.sort_by_key_shared(|(pos, _)| (g.wdist(here, *pos), *pos));
        for (pos, repair) in jobs {
            if pos == here {
                let order = if repair {
                    Action::RepairImprovement { unit: uid }
                } else {
                    Action::Improve {
                        unit: uid,
                        improvement: crate::name!("mine"),
                    }
                };
                if g.apply(pid, &order).is_ok() {
                    think!(self.journal(), Military, Decision,
                        "A Builder {} our uranium", if repair { "repairs the mine on" } else { "mines" };
                        "every nuclear device costs some, and only the last civilization standing wins";
                        pos);
                    return Some(true);
                }
                continue;
            }
            if let Some(to) = g.route_step(uid, pos, 0) {
                if !g.fallout_at(to) && g.apply(pid, &Action::Move { unit: uid, to }).is_ok() {
                    return Some(true);
                }
            }
        }
        None
    }
}
