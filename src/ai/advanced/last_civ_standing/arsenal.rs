//! The final war's nuclear program: which city runs the Manhattan Project,
//! which builds the next device, what carries it, and which queues stop
//! building for a peace that is not coming.

use super::*;

/// Devices a seat holds before its cities go back to soldiers. A device in
/// stock charges 14 to 16 Gold a turn, more than any soldier, and a seat that
/// goes broke disbands the launchers it needs to be rid of them: with the
/// ones still being built left out of the count, three of six empires stood
/// at 0 Gold with no army and up to 12 devices nobody could fire (seed 14,
/// 100 turns in).
pub(super) const FINAL_WAR_STOCKPILE: i64 = 3;

/// Launchers a seat wants once it can build a device.
pub(super) const FINAL_WAR_CARRIERS: usize = 3;

/// Turns of its deficit in the bank below which a seat turns Production into
/// Gold.
const FINAL_WAR_RESCUE_TURNS: f64 = 5.0;

/// Where a seat's nuclear program stands.
pub(super) struct Arsenal {
    manhattan: bool,
    ivy: bool,
    pub(super) devices: i64,
    queued: Vec<Name>,
    carriers: usize,
    silos: usize,
    engineers: usize,
    /// Whether a silo or a carrier of ours has a rival city in range.
    in_reach: bool,
}

impl AdvancedAi {
    /// EXPERIMENT ONLY.
    pub(super) fn final_war_stockpile() -> i64 {
        if doctrine() {
            5
        } else {
            FINAL_WAR_STOCKPILE
        }
    }

    fn final_war_arsenal(g: &Game, pid: usize) -> Arsenal {
        let player = &g.players[pid];
        let count = |key: &str| player.counters.get(key).copied().unwrap_or(0).max(0);
        let cities = g.player_city_ids(pid);
        let mut queued = Vec::new();
        for cid in &cities {
            match g.cities[cid].queue.first() {
                Some(Item::Project { project }) => queued.push(*project),
                Some(Item::Unit { unit }) => queued.push(*unit),
                _ => {}
            }
        }
        let silo_tiles: Vec<Pos> = cities
            .iter()
            .flat_map(|cid| g.cities[cid].owned_tiles.iter())
            .copied()
            .filter(|pos| {
                g.map.get(*pos).is_some_and(|tile| {
                    tile.improvement.as_deref() == Some("missile_silo") && !tile.pillaged
                })
            })
            .collect();
        let silos = silo_tiles.len();
        let range = g.rules.wmds["nuclear_device"].icbm_strike_range;
        let launch_tiles: Vec<Pos> = g
            .player_unit_ids(pid)
            .into_iter()
            .map(|uid| &g.units[&uid])
            .filter(|unit| g.rules.units[unit.kind].wmd_capable)
            .map(|unit| unit.pos)
            .chain(silo_tiles)
            .collect();
        let in_reach = g.cities.values().any(|city| {
            final_war_enemy(g, pid, city.owner)
                && launch_tiles
                    .iter()
                    .any(|pos| g.wdist(*pos, city.pos) <= range)
        });
        let units = g.player_unit_ids(pid);
        Arsenal {
            manhattan: player.science_projects.contains("manhattan_project"),
            ivy: player.science_projects.contains("operation_ivy"),
            devices: count("project_effect:nuclear_devices")
                + count("project_effect:thermonuclear_devices"),
            carriers: units
                .iter()
                .filter(|uid| g.rules.units[g.units[uid].kind].wmd_capable)
                .count()
                + queued
                    .iter()
                    .filter(|name| {
                        g.rules
                            .units
                            .get_interned(**name)
                            .is_some_and(|u| u.wmd_capable)
                    })
                    .count(),
            engineers: units
                .iter()
                .filter(|uid| g.units[uid].kind == "military_engineer")
                .count()
                + queued
                    .iter()
                    .filter(|name| name.as_str() == "military_engineer")
                    .count(),
            silos,
            in_reach,
            queued,
        }
    }

    /// What the nuclear program asks of this city next, if anything.
    fn final_war_program_item(
        &self,
        g: &Game,
        pid: usize,
        arsenal: &Arsenal,
        offered: &[Item],
    ) -> Option<Item> {
        let project = |name: &str| {
            offered
                .iter()
                .find(|item| matches!(item, Item::Project { project } if project == name))
                .cloned()
        };
        let unit = |name: &str| {
            offered
                .iter()
                .find(|item| matches!(item, Item::Unit { unit } if unit == name))
                .cloned()
        };
        let building = |name: &str| arsenal.queued.iter().any(|item| item.as_str() == name);
        if !arsenal.manhattan {
            return (!building("manhattan_project"))
                .then(|| project("manhattan_project"))
                .flatten();
        }
        if arsenal.carriers < FINAL_WAR_CARRIERS {
            if let Some(boat) = unit("nuclear_submarine") {
                return Some(boat);
            }
        }
        // A silo fires for free and as often as there are devices, but it
        // stands still: it is for an empire whose boats, if it has any, cannot
        // sail to the war. With both, twelve worlds ended no sooner than with
        // submarines alone.
        if !arsenal.in_reach
            && arsenal.engineers == 0
            && self.final_war_silo_site(g, pid, None).is_some()
        {
            if let Some(engineer) = unit("military_engineer") {
                return Some(engineer);
            }
        }
        if arsenal.carriers + arsenal.silos == 0 {
            return None;
        }
        if !arsenal.ivy
            && !building("operation_ivy")
            && arsenal
                .queued
                .iter()
                .any(|q| q.as_str() == "build_nuclear_device")
        {
            if let Some(ivy) = project("operation_ivy") {
                return Some(ivy);
            }
        }
        if !Self::final_war_builds_devices(g, pid, arsenal) {
            return None;
        }
        let thermo = arsenal
            .queued
            .iter()
            .filter(|q| q.as_str() == "build_thermonuclear_device")
            .count();
        let plain = arsenal
            .queued
            .iter()
            .filter(|q| q.as_str() == "build_nuclear_device")
            .count();
        if thermo * 3 < plain {
            if let Some(item) = project("build_thermonuclear_device") {
                return Some(item);
            }
        }
        project("build_nuclear_device")
    }

    /// Research in a final war: the bomb, then what launches it, then the
    /// thermonuclear bomb and the machine that walks through its fallout.
    pub(in crate::ai::advanced) fn final_war_tech_bonus(
        &self,
        g: &Game,
        pid: usize,
        tech: &str,
    ) -> f64 {
        if !fights_the_final_war(g, pid) {
            return 0.0;
        }
        let goals: &[&str] = if doctrine() {
            &[
                "advanced_flight",
                "nuclear_fission",
                "stealth_technology",
                "telecommunications",
                "nuclear_fusion",
            ]
        } else {
            &[
                "nuclear_fission",
                "telecommunications",
                "robotics",
                "nuclear_fusion",
            ]
        };
        goals
            .iter()
            .copied()
            .find(|goal| !g.players[pid].techs.contains(&Name::new(goal)))
            .filter(|goal| self.tech_leads_to(g, tech, goal))
            .map_or(0.0, |_| 2_000.0)
    }

    /// Whether another device is worth starting: something can launch it, the
    /// stock is short of [`FINAL_WAR_STOCKPILE`], and the treasury carries it.
    fn final_war_builds_devices(g: &Game, pid: usize, arsenal: &Arsenal) -> bool {
        let coming = arsenal
            .queued
            .iter()
            .filter(|name| {
                matches!(
                    name.as_str(),
                    "build_nuclear_device" | "build_thermonuclear_device"
                )
            })
            .count() as i64;
        let launchers = (arsenal.carriers + 2 * arsenal.silos) as i64;
        arsenal.devices + coming < Self::final_war_stockpile() + 2 * launchers
            && Self::final_war_keeps_devices(g, pid, arsenal)
    }

    /// Whether a device already being built is still worth finishing.
    fn final_war_keeps_devices(g: &Game, pid: usize, arsenal: &Arsenal) -> bool {
        arsenal.carriers + arsenal.silos > 0
            && arsenal.devices < Self::final_war_stockpile()
            && (arsenal.devices == 0
                || Self::final_war_treasury_carries(
                    g,
                    pid,
                    g.rules.wmds["thermonuclear_device"].maintenance,
                ))
    }

    /// Whether a queue head is work for a peace that is not coming: projects
    /// other than the nuclear program and repairs, and the civilians a total
    /// war has no use for.
    fn final_war_head_is_idle_work(
        &self,
        g: &Game,
        pid: usize,
        arsenal: &Arsenal,
        head: &Item,
    ) -> bool {
        match head {
            Item::Project { project }
                if matches!(
                    project.as_str(),
                    "build_nuclear_device" | "build_thermonuclear_device"
                ) =>
            {
                !Self::final_war_keeps_devices(g, pid, arsenal)
            }
            Item::Project { project } => !matches!(
                project.as_str(),
                "manhattan_project" | "operation_ivy" | "repair_outer_defenses"
            ),
            Item::Unit { unit } => {
                let spec = &g.rules.units[*unit];
                spec.class != "military" && spec.class != "support" && unit != "trader"
                    || self.final_war_keeps_the_uranium(g, pid, head)
            }
            _ => false,
        }
    }

    /// The project that turns this city's Production into Gold, and the Gold a
    /// turn it pays.
    fn final_war_gold_project(g: &Game, cid: u32, offered: &[Item]) -> Option<(Item, f64)> {
        let production = g.city_yields(cid).production;
        offered
            .iter()
            .filter_map(|item| {
                let Item::Project { project } = item else {
                    return None;
                };
                let gold = g.rules.projects[*project].ongoing_yields.get("gold")?;
                Some((item.clone(), production * gold / 100.0))
            })
            .max_by(|left, right| left.1.total_cmp(&right.1))
    }

    /// Gold a turn a seat about to run out of it is short of. An empty
    /// treasury disbands the army and takes Amenities from every city, which
    /// costs more Gold than it saves: one empire of eighteen cities, the
    /// largest of its world, lost its army 20 turns into the war and fell from
    /// -54 Gold a turn to -170 before its rivals ended it.
    fn final_war_gold_short(g: &Game, pid: usize) -> f64 {
        let player = &g.players[pid];
        if lever(0)
            && player.gold_per_turn < 0.0
            && player.gold < FINAL_WAR_RESCUE_TURNS * -player.gold_per_turn
        {
            -player.gold_per_turn
        } else {
            0.0
        }
    }

    /// The final war's production: the nuclear program first, then the land
    /// soldier the scorer rates best for as long as income carries one more.
    /// `last_word` also takes the queues of cities busy with work a total war
    /// has no use for, after every other writer of the turn.
    pub(super) fn final_war_queues(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        last_word: bool,
    ) {
        if !fights_the_final_war(g, pid) {
            return;
        }
        let mut cities = g.player_city_ids(pid);
        cities.sort_by_cached_key(|cid| {
            (
                std::cmp::Reverse(g.city_yields(*cid).production.round() as i64),
                *cid,
            )
        });
        if last_word {
            self.final_war_scraps_the_robots(g, pid);
        }
        let builder_city = Self::final_war_builder_city(g, pid);
        let mut pending: f64 = cities
            .iter()
            .filter_map(|cid| match g.cities[cid].queue.first() {
                Some(Item::Unit { unit }) => Some(g.rules.units[unit].maintenance),
                _ => None,
            })
            .sum();
        let mut short = Self::final_war_gold_short(g, pid);
        for cid in cities {
            // Before anything else, a seat stays out of bankruptcy.
            if short > 0.0 {
                let offered = g.producible_items(pid, cid);
                if let Some((item, gold)) = Self::final_war_gold_project(g, cid, &offered) {
                    if g.cities[&cid].queue.first() == Some(&item) {
                        continue;
                    }
                    let name = g.cities[&cid].name.clone();
                    let what = Self::plain_item(&item);
                    if g.apply(pid, &Action::Produce { city: cid, item }).is_ok() {
                        think!(self.journal(), Cities, Decision,
                            "{name} turns to {what} to pay for the war";
                            "the treasury is {short:.0} Gold a turn short and almost empty; this pays {gold:.0}");
                        short -= gold;
                        continue;
                    }
                }
            }
            let arsenal = Self::final_war_arsenal(g, pid);
            let digs = builder_city == Some(cid);
            match g.cities[&cid].queue.first() {
                None => {}
                // The uranium does not wait for a soldier or a Wonder.
                Some(Item::Unit { unit }) if digs && unit == "builder" => continue,
                Some(_) if digs && last_word => {}
                Some(head)
                    if last_word && self.final_war_head_is_idle_work(g, pid, &arsenal, head) => {}
                // The Manhattan Project does not wait for the best city to
                // finish what it is doing.
                Some(Item::Building { .. } | Item::Project { .. } | Item::Wonder { .. })
                    if last_word && !arsenal.manhattan => {}
                Some(_) => continue,
            }
            let busy = !g.cities[&cid].queue.is_empty();
            let offered = g.producible_items(pid, cid);
            // A city struck once stays open until its center is repaired.
            let center = g.cities[&cid].pos;
            let ruin = offered
                .iter()
                .find(|item| matches!(item, Item::Repair { repair, pos } if repair == "district" && *pos == center))
                .cloned();
            let digger = offered
                .iter()
                .find(|item| digs && matches!(item, Item::Unit { unit } if unit == "builder"))
                .cloned();
            let program = ruin
                .or(digger)
                .or_else(|| self.final_war_program_item(g, pid, &arsenal, &offered))
                .or_else(|| {
                    self.final_war_wing_item(g, pid, cid, &offered)
                        .filter(|item| match item {
                            Item::Unit { unit } if lever(0) => Self::final_war_treasury_carries(
                                g,
                                pid,
                                pending + g.rules.units[*unit].maintenance,
                            ),
                            _ => true,
                        })
                });
            // Leaving a project that pays Gold costs that Gold.
            let leaves = match g.cities[&cid].queue.first() {
                Some(head) if lever(0) => {
                    Self::final_war_gold_project(g, cid, std::slice::from_ref(head))
                        .map_or(0.0, |(_, gold)| gold)
                }
                _ => 0.0,
            };
            if program.is_none()
                && busy
                && g.cities[&cid]
                    .queue
                    .first()
                    .is_some_and(|head| !self.final_war_head_is_idle_work(g, pid, &arsenal, head))
            {
                continue;
            }
            let item = program.or_else(|| {
                let counts = self.counts(g, pid);
                let mut best: Option<(f64, Item)> = None;
                for item in offered {
                    let Item::Unit { unit } = &item else { continue };
                    let spec = &g.rules.units[unit];
                    if spec.class != "military"
                        || spec.domain.as_deref() == Some("sea")
                        || spec.promotion_class == "recon"
                        || !Self::final_war_treasury_carries(
                            g,
                            pid,
                            pending + leaves + spec.maintenance,
                        )
                    {
                        continue;
                    }
                    let value = self.production_value(g, pid, cid, &item, plan, &counts);
                    if value.is_finite()
                        && value > -1_000.0
                        && best.as_ref().is_none_or(|(old, _)| value > *old)
                    {
                        best = Some((value, item));
                    }
                }
                best.map(|(_, item)| item)
            });
            let Some(item) = item else { continue };
            if g.cities[&cid].queue.first() == Some(&item) {
                continue;
            }
            let upkeep = match &item {
                Item::Unit { unit } => g.rules.units[unit].maintenance,
                _ => 0.0,
            };
            let name = g.cities[&cid].name.clone();
            let what = Self::plain_item(&item);
            if g.apply(pid, &Action::Produce { city: cid, item }).is_ok() {
                pending += upkeep;
                think!(self.journal(), Cities, Decision,
                    "{name} turns to {what} for the final war";
                    "only the last civilization standing wins; {} devices in stock, {} launchers and {} silos",
                    arsenal.devices, arsenal.carriers, arsenal.silos);
            }
        }
    }

    /// The best tile for a Missile Silo: legal ground of ours nearest a rival
    /// city, inside a device's range of it, out of every silo's reach today.
    /// `from` ranks tiles an Engineer standing there reaches sooner first.
    pub(super) fn final_war_silo_site(
        &self,
        g: &Game,
        pid: usize,
        from: Option<Pos>,
    ) -> Option<Pos> {
        let range = g.rules.wmds["nuclear_device"].icbm_strike_range;
        let targets: Vec<Pos> = g
            .cities
            .values()
            .filter(|city| {
                final_war_enemy(g, pid, city.owner) && g.players[pid].explored.contains(&city.pos)
            })
            .map(|city| city.pos)
            .collect();
        let silo = crate::name!("missile_silo");
        let mut silos = Vec::new();
        let mut open = Vec::new();
        for cid in g.player_city_ids(pid) {
            for pos in &g.cities[&cid].owned_tiles {
                let Some(tile) = g.map.get(*pos) else {
                    continue;
                };
                if tile.improvement == Some(silo) {
                    silos.push(*pos);
                } else if tile.improvement.is_none() && tile.district.is_none() {
                    open.push(*pos);
                }
            }
        }
        let covered = |target: Pos| silos.iter().any(|pos| g.wdist(*pos, target) <= range);
        let uncovered: Vec<Pos> = targets.into_iter().filter(|t| !covered(*t)).collect();
        if uncovered.is_empty() {
            return None;
        }
        open.into_iter()
            .filter_map(|pos| {
                let reached = uncovered
                    .iter()
                    .filter(|target| g.wdist(pos, **target) <= range)
                    .count();
                if reached == 0
                    || g.fallout_at(pos)
                    || !g
                        .valid_improvements_among(pid, pos, Some(&[silo]))
                        .contains(&silo)
                {
                    return None;
                }
                let walk = from.map_or(0, |from| g.wdist(from, pos));
                Some((reached as i32 * 4 - walk, std::cmp::Reverse(pos), pos))
            })
            .max()
            .map(|(_, _, pos)| pos)
    }

    /// A Military Engineer digs the next Missile Silo. `None` leaves it to
    /// its ordinary work.
    pub(in crate::ai::advanced) fn final_war_engineer_step(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
    ) -> Option<bool> {
        if !fights_the_final_war(g, pid) {
            return None;
        }
        let here = g.units[&uid].pos;
        let site = self.final_war_silo_site(g, pid, Some(here))?;
        if site == here {
            return Some(
                g.apply(
                    pid,
                    &Action::Improve {
                        unit: uid,
                        improvement: crate::name!("missile_silo"),
                    },
                )
                .is_ok(),
            );
        }
        g.route_step(uid, site, 0)?;
        Some(self.base.step_toward(g, pid, uid, site))
    }
}
