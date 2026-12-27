//! A capital's local headcount does not make obsolete troops credible against
//! much stronger raiders. In the native Deity duel at Uruk (20261203T202001Z,
//! t150), two Mechanized Infantry faced a 59-defense capital with a weaker
//! local guard. Its wall shot did four damage and its next build was a Settler.

use super::*;

const NEAR: i32 = 2;
const APPROACH: i32 = 4;
const GUARD: i32 = 3;
#[allow(non_snake_case)]
#[inline(always)]
fn RAIDER_MIN_HP() -> i32 { crate::ai::knobs::i(1305, 65) }
#[allow(non_snake_case)]
#[inline(always)]
fn RAIDER_MIN_STRENGTH() -> f64 { crate::ai::knobs::f(1306, 65.0) }
#[allow(non_snake_case)]
#[inline(always)]
fn CITY_OVERMATCH() -> f64 { crate::ai::knobs::f(299, 12.0) }
#[allow(non_snake_case)]
#[inline(always)]
fn GUARD_TOLERANCE() -> f64 { crate::ai::knobs::f(782, 15.0) }
#[allow(non_snake_case)]
#[inline(always)]
fn MAX_TRAIN_TURNS() -> f64 { crate::ai::knobs::f(999, 3.0) }

fn land_line(spec: &crate::rules::UnitSpec) -> bool {
    spec.class == "military"
        && spec.domain.as_deref().is_none_or(|domain| domain == "land")
        && spec.promotion_class != "recon"
        && spec.is_melee_capable()
}

impl AdvancedAi {
    pub(super) fn claim_native_capital_elite_defense(&mut self, g: &mut Game, pid: usize) {
        if g.host_observed.is_empty() {
            return;
        }
        let Some(cid) = Self::capital_watch_city(g, pid) else {
            return;
        };
        let Some(item) = self.native_capital_elite_defender(g, pid, cid) else {
            return;
        };
        if self.live_war_economy_requires_recovery(g, pid, &self.counts(g, pid)) {
            return;
        }
        if g.apply(
            pid,
            &Action::Produce {
                city: cid,
                item: item.clone(),
            },
        )
        .is_ok()
        {
            self.clear_idle_production_streak(cid);
            if self.journal().wants(crate::reasoning::Level::Decision) {
                let city_name = g.cities[&cid].name.clone();
                think!(self.journal(), Military, Decision,
                    "{} starts {} against elite barbarian raiders",
                    city_name, Self::plain_item(&item);
                    "two visible raiders have a short land approach and the local guard cannot match them");
            }
        }
    }

    /// Replace only an idle queue or an unpaid Settler and only with a legal,
    /// promptly trainable option from the same native production menu.
    fn native_capital_elite_defender(&self, g: &Game, pid: usize, cid: u32) -> Option<Item> {
        let city = g.cities.get(&cid)?;
        if city.owner != pid
            || city.original_owner != pid
            || !city.is_capital
            || g.difficulty != "deity"
            || g.map_script != crate::setup::MapScript::Pangaea
            || !self.conquest_or_score_seat(g)
            || !battle_planner::DangerField::native_duel_city_trade(g, pid)
            || city.queue.first().is_some_and(|item| {
                !matches!(item, Item::Unit { unit } if unit == "settler")
                    || g.item_invested_production(cid, item) > 0.0
            })
        {
            return None;
        }
        let city_defense = *g.observed_city_strength.get(&cid)?;
        if !city_defense.is_finite() || city_defense <= 0.0 {
            return None;
        }
        let barb = g.barb_pid?;
        let at = city.pos;
        let mut raiders = BTreeMap::<Pos, Vec<f64>>::new();
        let minimum = RAIDER_MIN_STRENGTH().max(city_defense + CITY_OVERMATCH());
        for uid in g.player_unit_ids(barb) {
            let u = &g.units[&uid];
            if g.wdist_capped(u.pos, at, APPROACH) <= APPROACH
                && u.hp >= RAIDER_MIN_HP()
                && g.host_observed.contains(&u.pos)
                && g.unit_visible_to(uid, pid)
                && land_line(&g.rules.units[u.kind])
                && !g.is_embarked(u)
            {
                let strength = g.unit_strength(u, false);
                if strength >= minimum {
                    raiders.entry(u.pos).or_default().push(strength);
                }
            }
        }
        if raiders.values().map(Vec::len).sum::<usize>() < 2 {
            return None;
        }

        // Dry path length is a proximity check, not a predicted combat ETA.
        // Never confirm a route through unknown land, water or another city.
        let mut road = VecDeque::from([(at, 0)]);
        let mut visited = BTreeSet::from([at]);
        let mut reachable = 0;
        let mut near = false;
        let mut weakest = f64::INFINITY;
        let mut best_guard = 0.0_f64;
        while let Some((pos, steps)) = road.pop_front() {
            if let Some(strengths) = raiders.get(&pos) {
                reachable += strengths.len();
                near |= steps <= NEAR;
                for strength in strengths {
                    weakest = weakest.min(*strength);
                }
            }
            if steps <= GUARD {
                for &uid in g.unit_ids_at(pos) {
                    let u = &g.units[&uid];
                    if u.owner == pid
                        && u.hp >= RAIDER_MIN_HP()
                        && land_line(&g.rules.units[u.kind])
                        && !g.is_embarked(u)
                    {
                        best_guard = best_guard.max(g.unit_strength(u, true));
                    }
                }
            }
            if steps == APPROACH {
                continue;
            }
            for next in g.nbrs(pos) {
                if visited.insert(next)
                    && (g.players[pid].explored.contains(&next) || g.host_observed.contains(&next))
                    && g.city_at(next).is_none()
                    && !g.unseen_major_borders.contains(&next)
                    && g.map.get(next).is_some_and(|tile| {
                        !g.rules.is_unknown(tile)
                            && !g.rules.is_water(tile)
                            && g.rules.is_passable(tile)
                    })
                {
                    road.push_back((next, steps + 1));
                }
            }
        }
        if !near || reachable < 2 || best_guard >= weakest - GUARD_TOLERANCE() {
            return None;
        }

        g.rules
            .units
            .iter()
            .filter_map(|(&unit, spec)| {
                if !land_line(spec)
                    || spec.strength < (city_defense - CITY_OVERMATCH()).max(40.0)
                    || g.unit_is_obsolete(pid, unit)
                {
                    return None;
                }
                let item = Item::Unit { unit };
                let turns = g.host_production_turns(cid, &item)?;
                (turns.is_finite()
                    && turns > 0.0
                    && turns <= MAX_TRAIN_TURNS()
                    && g.can_produce(pid, cid, &item))
                .then_some((item, spec.strength, turns, unit))
            })
            .min_by(|a, b| {
                b.1.total_cmp(&a.1)
                    .then(a.2.total_cmp(&b.2))
                    .then(a.3.as_str().cmp(b.3.as_str()))
            })
            .map(|(item, _, _, _)| item)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(unit: &str) -> Item {
        Item::Unit {
            unit: Name::new(unit),
        }
    }

    fn quote(g: &mut Game, cid: u32, kind: &str, turns: f64) {
        Arc::make_mut(&mut g.host_buildable)
            .entry(cid)
            .or_default()
            .insert(
                Game::production_block_key(&unit(kind)),
                crate::game::HostMenuEntry {
                    cost: Some(125.0),
                    turns: Some(turns),
                },
            );
    }

    fn uruk() -> (Game, u32, [u32; 2], AdvancedAi) {
        let mut g = Game::new_full(2, 32, 20, 936_221, 250, 0, true);
        for pid in 0..g.players.len() {
            for uid in g.player_unit_ids(pid) {
                g.remove_unit(uid);
            }
        }
        g.difficulty = "deity".into();
        g.game_speed = crate::setup::GameSpeed::Online;
        g.map_script = crate::setup::MapScript::Pangaea;
        g.victory_conditions = crate::game::VictoryConditions::parse("domination,score").unwrap();
        g.turn = 150;
        let home = (16, 10);
        let dry = g.wdisk(home, APPROACH);
        for pos in &dry {
            let tile = g.map.tiles.get_mut(pos).unwrap();
            tile.terrain = crate::name!("grassland");
            tile.hills = false;
            tile.feature = None;
        }
        let cid = g.place_city(0, home, Some("Uruk".into()));
        g.host_observed = Arc::new(dry.iter().copied().collect());
        Arc::make_mut(&mut g.observed_city_strength).insert(cid, 59.0);
        g.players[0].techs.insert(crate::name!("metal_casting"));
        quote(&mut g, cid, "pike_and_shot", 3.0);
        quote(&mut g, cid, "horseman", 1.0);
        for (i, kind) in ["man_at_arms", "pike_and_shot", "pike_and_shot"]
            .into_iter()
            .enumerate()
        {
            let at = g.nbrs(home)[i];
            g.spawn_test_unit(kind, 0, at);
        }
        let barb = g.barb_pid.unwrap();
        let raiders = [2, 4].map(|distance| {
            let pos = *dry.iter().find(|&&p| g.wdist(home, p) == distance).unwrap();
            g.spawn_test_unit("mechanized_infantry", barb, pos)
        });
        (
            g,
            cid,
            raiders,
            AdvancedAi::targeting(VictoryTarget::Domination),
        )
    }

    #[test]
    fn weaker_headcount_does_not_make_the_capital_safe() {
        let (mut g, cid, _, mut ai) = uruk();
        let pike = unit("pike_and_shot");
        assert!(g.can_produce(0, cid, &pike));
        assert_eq!(
            ai.native_capital_elite_defender(&g, 0, cid),
            Some(pike.clone())
        );
        g.cities.get_mut(&cid).unwrap().queue = vec![unit("settler")];
        assert_eq!(
            ai.native_capital_elite_defender(&g, 0, cid),
            Some(pike.clone())
        );
        ai.claim_native_capital_elite_defense(&mut g, 0);
        assert_eq!(g.cities[&cid].queue.first(), Some(&pike));
    }

    #[test]
    fn visible_dry_approach_and_actual_overmatch_are_both_required() {
        let (fixture, cid, [near, far], ai) = uruk();
        for control in [
            "single",
            "fog",
            "water",
            "far",
            "hurt",
            "strong city",
            "modern guard",
        ] {
            let mut g = fixture.clone();
            let home = g.cities[&cid].pos;
            match control {
                "single" => g.remove_unit(far),
                "fog" => {
                    let pos = g.units[&far].pos;
                    Arc::make_mut(&mut g.host_observed).remove(&pos);
                }
                "water" => {
                    for tile in g.nbrs(home) {
                        g.map.tiles.get_mut(&tile).unwrap().terrain = crate::name!("coast");
                    }
                }
                "far" => {
                    let at = g
                        .wdisk(home, 3)
                        .into_iter()
                        .find(|&p| g.wdist(home, p) == 3)
                        .unwrap();
                    g.remove_unit(near);
                    g.spawn_test_unit("mechanized_infantry", g.barb_pid.unwrap(), at);
                }
                "hurt" => g.units.get_mut(&far).unwrap().hp = 30,
                "strong city" => {
                    Arc::make_mut(&mut g.observed_city_strength).insert(cid, 76.0);
                }
                "modern guard" => {
                    g.spawn_test_unit("mechanized_infantry", 0, home);
                }
                _ => unreachable!(),
            }
            assert_eq!(
                ai.native_capital_elite_defender(&g, 0, cid),
                None,
                "{control}"
            );
        }
    }

    #[test]
    fn leaves_paid_work_and_nonmatching_games_alone_and_requires_a_fast_legal_quote() {
        let (fixture, cid, _, ai) = uruk();
        for control in [
            "paid settler",
            "wall",
            "no quote",
            "slow",
            "illegal",
            "three seats",
            "immortal",
            "standard",
            "science on",
        ] {
            let mut g = fixture.clone();
            let city = g.cities.get_mut(&cid).unwrap();
            match control {
                "paid settler" => {
                    city.queue = vec![unit("settler")];
                    city.production = 20.0;
                }
                "wall" => {
                    city.queue = vec![Item::Building {
                        building: crate::name!("walls"),
                    }]
                }
                "no quote" => Arc::make_mut(&mut g.host_buildable).clear(),
                "slow" => quote(&mut g, cid, "pike_and_shot", 4.0),
                "illegal" => {
                    g.players[0].techs.remove(&crate::name!("metal_casting"));
                }
                "three seats" => {
                    let mut players: Vec<_> = g.players.clone().into();
                    players.insert(2, players[1].clone());
                    g.players = players.into();
                }
                "immortal" => g.difficulty = "immortal".into(),
                "standard" => g.game_speed = crate::setup::GameSpeed::Standard,
                "science on" => g.victory_conditions.science = true,
                _ => unreachable!(),
            }
            assert_eq!(
                ai.native_capital_elite_defender(&g, 0, cid),
                None,
                "{control}"
            );
        }
    }
}
