//! Give a native duel's original capital one interceptor against observed bombers.

use super::*;

mod ground;

/// Covers the host's seven-turn Bogotá offer without consuming a slow queue.
const MAX_FIGHTER_TURNS: f64 = 8.0;
const MIN_FIGHTER_STRENGTH: f64 = 95.0;
const HOME_GOLD_FLOOR: f64 = 25.0;
const PATROL_RUNWAY: f64 = 3.0;

fn fighter_spec(spec: &crate::rules::UnitSpec) -> bool {
    spec.promotion_class == "air_fighter" && spec.strength >= MIN_FIGHTER_STRENGTH
}

fn bomber_spec(spec: &crate::rules::UnitSpec) -> bool {
    spec.promotion_class == "air_bomber" && spec.bombard_strength >= 90.0
}

impl AdvancedAi {
    /// Bolívar had three Bombers and no interceptors on native t163. Russia
    /// showed two Bombers in range of Bogotá while denouncing us. The host
    /// offered a seven-turn Fighter from the empty capital queue. The later
    /// war opened on t172 and the next board had lost all outer and city HP.
    fn native_capital_bomber_contact(&self, g: &Game, pid: usize) -> Option<u32> {
        self.native_capital_bomber_contact_for(g, pid, false)
    }

    pub(self) fn native_capital_bomber_contact_for(
        &self,
        g: &Game,
        pid: usize,
        war_only: bool,
    ) -> Option<u32> {
        let general = self.plays_planning_rules();
        if general {
            if pid != crate::game::MIRRORED_SEAT || g.host_observed.is_empty() {
                return None;
            }
        } else if g.difficulty != "deity"
            || g.map_script != crate::setup::MapScript::Pangaea
            || !battle_planner::DangerField::native_duel_city_trade(g, pid)
            || !g.has_met(pid, 1)
            || g.same_team(pid, 1)
        {
            return None;
        }
        let rival_threatens = |rival: usize| {
            if rival == pid
                || !g
                    .players
                    .get(rival)
                    .is_some_and(|p| p.alive && p.is_major())
                || !g.has_met(pid, rival)
                || g.same_team(pid, rival)
            {
                return false;
            }
            if g.is_at_war(pid, rival) {
                return true;
            }
            !war_only
                && !g.are_friends(pid, rival)
                && !g.are_allied(pid, rival)
                && g.peace_treaty_until(pid, rival).is_none()
                && g.players[rival]
                    .observed_diplomatic_state
                    .get(&pid)
                    .map(String::as_str)
                    == Some("DENOUNCED")
        };
        if !general && !rival_threatens(1) {
            return None;
        }
        let cid = Self::capital_watch_city(g, pid)?;
        let city = &g.cities[&cid];
        if city.hp <= 0 {
            return None;
        }
        let reachable = g.units.values().filter(|unit| {
            if (!general && unit.owner != 1)
                || (general && !rival_threatens(unit.owner))
                || unit.hp < 50
                || !bomber_spec(&g.rules.units[unit.kind])
            {
                return false;
            }
            let from = g.air_operation_origin(unit.id);
            let range = g.unit_attack_range(unit.id);
            g.host_observed.contains(&from)
                && g.unit_visible_to(unit.id, pid)
                && g.wdist_capped(from, city.pos, range) <= range
        });
        (reachable.take(2).count() == 2).then_some(cid)
    }

    fn capital_fighter_turn_cap(&self, g: &Game) -> f64 {
        if self.plays_planning_rules() {
            MAX_FIGHTER_TURNS.max(g.game_speed.scale(MAX_FIGHTER_TURNS))
        } else {
            MAX_FIGHTER_TURNS
        }
    }

    fn native_capital_local_fighter(g: &Game, pid: usize, cid: u32) -> Option<u32> {
        let center = g.cities[&cid].pos;
        g.units
            .values()
            .filter_map(|u| {
                let spec = &g.rules.units[u.kind];
                if u.owner != pid || u.hp < 50 || !fighter_spec(spec) {
                    return None;
                }
                let covers =
                    u.air_patrol && u.air_patrol_pos.is_some_and(|p| g.wdist(p, center) <= 1);
                let range = spec.moves.floor() as i32 + 1;
                let distance = g.wdist_capped(u.pos, center, range);
                (covers || distance <= range).then_some((!covers, distance, u.id))
            })
            .min()
            .map(|(_, _, id)| id)
    }

    fn native_capital_interceptor_runway(
        g: &Game,
        pid: usize,
        cid: u32,
        item: &Item,
        turns: f64,
        starting: bool,
    ) -> bool {
        let p = &g.players[pid];
        // A new reservation must count the other committed heads. Once this
        // one is paid for, a brief income dip may not cancel it if the bank
        // still carries the real deficit to launch and three turns of patrol.
        let income = p.gold_per_turn
            - if starting {
                Self::committed_queue_upkeep(g, pid, Some(cid))
            } else {
                0.0
            };
        p.gold
            >= HOME_GOLD_FLOOR
                + (-income).max(0.0) * turns.ceil()
                + (Self::item_added_upkeep(g, item) - income).max(0.0) * PATROL_RUNWAY
    }

    pub(super) fn reserve_native_capital_fighter(
        &self,
        g: &mut Game,
        pid: usize,
        confirmed_defense_city: Option<u32>,
    ) -> bool {
        let Some(cid) = self.native_capital_bomber_contact(g, pid) else {
            return false;
        };
        let c = &g.cities[&cid];
        let general = self.plays_planning_rules();
        let defer_to_ground_aa = if general {
            self.native_capital_bomber_contact_for(g, pid, true) == Some(cid)
                && g.producible_items(pid, cid)
                    .iter()
                    .any(|item| ground::is_ground_cover_item(g, item))
        } else {
            g.is_at_war(pid, 1)
        };
        if defer_to_ground_aa
            || confirmed_defense_city == Some(cid)
            || !c.queue.is_empty()
            || Self::native_capital_local_fighter(g, pid, cid).is_some()
            || g.player_city_ids(pid).into_iter().any(|other| {
                g.cities[&other].queue.iter().any(
                    |row| matches!(row, Item::Unit { unit } if fighter_spec(&g.rules.units[*unit])),
                )
            })
            || g.units
                .values()
                .filter(|u| u.owner == pid && u.hp >= 50 && bomber_spec(&g.rules.units[u.kind]))
                .take(2)
                .count()
                < 2
        {
            return false;
        }
        let max_turns = self.capital_fighter_turn_cap(g);
        let candidate = g
            .producible_items(pid, cid)
            .into_iter()
            .filter_map(|item| {
                let Item::Unit { unit } = item else {
                    return None;
                };
                let spec = &g.rules.units[unit];
                if !fighter_spec(spec)
                    || spec.requires_resource.is_some_and(|resource| {
                        g.players[pid]
                            .strategic_resources
                            .get(&resource)
                            .copied()
                            .unwrap_or(0.0)
                            < spec.resource_cost + spec.resource_maintenance * PATROL_RUNWAY
                    })
                {
                    return None;
                }
                let turns = g.host_production_turns(cid, &item)?;
                if !(0.0 < turns && turns <= max_turns)
                    || turns + PATROL_RUNWAY >= f64::from(g.max_turns.saturating_sub(g.turn))
                    || !Self::native_capital_interceptor_runway(g, pid, cid, &item, turns, true)
                {
                    return None;
                }
                Some((turns, spec.strength, unit, item))
            })
            .min_by(|a, b| {
                a.0.total_cmp(&b.0)
                    .then(b.1.total_cmp(&a.1))
                    .then(a.2.cmp(&b.2))
            });
        let Some((turns, _, _, item)) = candidate else {
            return false;
        };
        if g.apply(
            pid,
            &Action::Produce {
                city: cid,
                item: item.clone(),
            },
        )
        .is_err()
        {
            return false;
        }
        think!(self.journal(), Military, Decision,
            "{} starts {} to cover its capital", g.cities[&cid].name, Self::plain_item(&item);
            "two visible rival bombers already reach the city; the host quotes {turns:.0} turns for one interceptor";
            g.cities[&cid].pos);
        true
    }

    pub(super) fn native_capital_air_cover_queue(&self, g: &Game, pid: usize) -> Option<u32> {
        let cid = Self::capital_watch_city(g, pid)?;
        let head = g.cities[&cid].queue.first()?;
        self.native_capital_air_cover_queue_holds(g, pid, cid, head)
            .then_some(cid)
    }

    pub(super) fn native_capital_air_cover_queue_holds(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        item: &Item,
    ) -> bool {
        if self.native_capital_ground_cover_queue_holds(g, pid, cid, item) {
            return true;
        }
        let Item::Unit { unit } = *item else {
            return false;
        };
        if !fighter_spec(&g.rules.units[unit])
            || g.cities.get(&cid).and_then(|c| c.queue.first()) != Some(item)
            || self.native_capital_bomber_contact(g, pid) != Some(cid)
            || Self::native_capital_local_fighter(g, pid, cid).is_some()
        {
            return false;
        }
        let max_turns = self.capital_fighter_turn_cap(g);
        g.host_production_turns(cid, item).is_some_and(|turns| {
            0.0 < turns
                && turns <= max_turns
                && Self::native_capital_interceptor_runway(g, pid, cid, item, turns, false)
        })
    }

    /// One fighter stays on a legal patrol that intercepts for the center.
    /// An already covered patrol does not spend a sortie or move just to
    /// reproduce the order. The second fighter uses normal tactical scoring.
    pub(super) fn native_capital_fighter_post(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        legal: &[Action],
    ) -> Option<Option<Action>> {
        let u = g.units.get(&uid)?;
        if u.owner != pid || !fighter_spec(&g.rules.units[u.kind]) {
            return None;
        }
        let cid = self.native_capital_bomber_contact(g, pid)?;
        if Self::native_capital_local_fighter(g, pid, cid)? != uid {
            return None;
        }
        let center = g.cities[&cid].pos;
        if u.air_patrol && u.air_patrol_pos.is_some_and(|p| g.wdist(p, center) <= 1) {
            return Some(None);
        }
        legal
            .iter()
            .filter_map(|action| match action {
                Action::AirPatrol { unit, to } if *unit == uid && g.wdist(center, *to) <= 1 => {
                    Some((g.wdist(center, *to), g.wdist(u.pos, *to), *to, action))
                }
                _ => None,
            })
            .min_by_key(|&(ring, distance, to, _)| (ring, distance, to))
            .map(|(_, _, _, action)| Some(action.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::name;

    const HOME: Pos = (14, 12);
    const FIELD: Pos = (13, 12);
    const BOMBER_BASE: Pos = (16, 6);

    fn fighter() -> Item {
        Item::Unit {
            unit: name!("fighter"),
        }
    }

    pub(super) fn bogota() -> (Game, AdvancedAi, u32, u32, StrategicPlan) {
        let mut g = Game::new_full(2, 40, 24, 130237, 250, 0, false);
        for id in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(id);
        }
        g.barb_camps.clear();
        g.barb_naval_camps.clear();
        for tile in g.map.tiles.values_mut() {
            tile.terrain = name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
        }
        let cid = g.place_city(0, HOME, None);
        let rival = g.place_city(1, BOMBER_BASE, None);
        g.cities
            .get_mut(&cid)
            .unwrap()
            .districts
            .insert(name!("aerodrome"), FIELD);
        g.map.tiles.get_mut(&FIELD).unwrap().district = Some(name!("aerodrome"));
        g.current = 0;
        g.turn = 163;
        g.difficulty = "deity".into();
        g.game_speed = crate::setup::GameSpeed::Online;
        g.map_script = crate::setup::MapScript::Pangaea;
        g.host_observed = Arc::new(g.wdisk(HOME, 12).into_iter().collect());
        g.victory_conditions = crate::game::VictoryConditions::parse("domination,score").unwrap();
        g.players[0].met.insert(1);
        g.players[1]
            .observed_diplomatic_state
            .insert(0, "DENOUNCED".into());
        g.players[0].techs.insert(name!("advanced_flight"));
        g.players[0]
            .strategic_resources
            .insert(name!("aluminum"), 25.0);
        g.players[0].gold = 200.0;
        g.players[0].gold_per_turn = 19.66;
        for _ in 0..2 {
            g.spawn_test_unit("bomber", 0, (8, 12));
            g.spawn_test_unit("bomber", 1, BOMBER_BASE);
        }
        g.host_buildable = Arc::new(BTreeMap::from([(
            cid,
            BTreeMap::from([(
                Game::production_block_key(&fighter()),
                crate::game::HostMenuEntry {
                    cost: Some(260.0),
                    turns: Some(7.0),
                },
            )]),
        )]));
        let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
        ai.enable_upkeep_waits_for_the_income();
        let plan = StrategicPlan {
            strategy: GrandStrategy::Conquest,
            target_player: Some(1),
            target_city: Some(rival),
            threatened_city: None,
            desired_cities: 8,
            assessed_turn: g.turn,
        };
        (g, ai, cid, rival, plan)
    }

    /// `stalled-conquest-takes-science` moves a quiet duel to Score, and a seat
    /// dealt a victory this lobby lacks holds no live target. The capital still
    /// decides the game.
    #[cfg(any())]
    fn the_bombers_are_answered_whatever_the_seat_aims_at() {
        let (g, mut ai, cid, _, _) = bogota();
        for target in [
            Some(VictoryTarget::Score),
            Some(VictoryTarget::Science),
            None,
        ] {
            ai.victory_target = target;
            assert_eq!(
                ai.native_capital_bomber_contact(&g, 0),
                Some(cid),
                "{target:?}"
            );
        }
    }

    #[cfg(any())]
    fn the_quoted_fighter_starts_before_the_air_surge_and_finishes_on_a_paid_runway() {
        let (mut g, mut ai, cid, _, plan) = bogota();
        assert!(ai.air_surge_production_keeping_defense(&mut g, 0, None));
        assert_eq!(g.cities[&cid].queue.first(), Some(&fighter()));
        assert!(!ai.reserve_native_capital_fighter(&mut g, 0, None));

        g.turn += 1;
        g.players[0].gold = 95.0;
        g.players[0].gold_per_turn = -4.0;
        assert!(ai.upkeep_shortfall_holds(&g, 0, cid, &fighter(), false, &plan));
        assert_eq!(ai.native_capital_air_cover_queue(&g, 0), Some(cid));
        assert!(!ai.upkeep_wait_preempts(&g, 0, cid, &fighter(), &plan));
        g.players[0].gold = 65.0;
        assert!(ai.upkeep_wait_preempts(&g, 0, cid, &fighter(), &plan));
    }

    #[cfg(any())]
    fn one_fighter_patrols_the_original_capital_instead_of_the_foreign_objective() {
        let (mut g, ai, _, _, plan) = bogota();
        let defender = g.spawn_test_unit("fighter", 0, FIELD);
        let action = ai.advanced_air_action(&g, 0, defender, &plan).unwrap();
        assert!(matches!(action, Action::AirPatrol { unit, to }
            if unit == defender && g.wdist(to, HOME) <= 1));
        assert!(g.apply(0, &action).is_ok());
        assert!(ai.advanced_air_action(&g, 0, defender, &plan).is_none());
        g.at_war.insert((0, 1));
        assert_eq!(
            ai.native_capital_fighter_post(&g, 0, defender, &[]),
            Some(None)
        );
        let second = g.spawn_test_unit("fighter", 0, FIELD);
        assert_eq!(ai.native_capital_fighter_post(&g, 0, second, &[]), None);
    }

    #[cfg(any())]
    fn ordinary_peace_missing_evidence_and_committed_queues_do_not_train_a_fighter() {
        let (g, base_ai, cid, _, _) = bogota();
        for control in [
            "one bomber",
            "unseen",
            "range",
            "neutral",
            "war",
            "short gold",
            "short metal",
            "no quote",
            "slow quote",
            "existing queue",
            "local cover",
            "outside Deity",
        ] {
            let mut g = g.clone();
            let mut ai = base_ai.clone();
            let bomber = g.player_unit_ids(1)[0];
            match control {
                "one bomber" => g.remove_unit(bomber),
                "unseen" => {
                    Arc::make_mut(&mut g.host_observed).remove(&BOMBER_BASE);
                }
                "range" => g.units.get_mut(&bomber).unwrap().pos = (14, 0),
                "neutral" => g.players[1].observed_diplomatic_state.clear(),
                "war" => {
                    g.at_war.insert((0, 1));
                    ai.set_rival_rules_frozen();
                }
                "short gold" => {
                    g.players[0].gold = 5.0;
                    g.players[0].gold_per_turn = -5.0;
                }
                "short metal" => {
                    g.players[0]
                        .strategic_resources
                        .insert(name!("aluminum"), 1.0);
                }
                "no quote" => {
                    Arc::make_mut(&mut g.host_buildable).remove(&cid);
                }
                "slow quote" => {
                    Arc::make_mut(&mut g.host_buildable)
                        .get_mut(&cid)
                        .unwrap()
                        .get_mut(&Game::production_block_key(&fighter()))
                        .unwrap()
                        .turns = Some(9.0);
                }
                "existing queue" => g.cities.get_mut(&cid).unwrap().queue.push(Item::Building {
                    building: name!("granary"),
                }),
                "local cover" => {
                    g.spawn_test_unit("fighter", 0, FIELD);
                }
                "outside Deity" => {
                    g.difficulty = "immortal".into();
                    ai.set_rival_rules_frozen();
                }
                _ => unreachable!(),
            }
            assert!(
                !ai.reserve_native_capital_fighter(&mut g, 0, None),
                "{control}"
            );
        }
        assert!(!base_ai.reserve_native_capital_fighter(&mut g.clone(), 0, Some(cid)));
    }

    #[cfg(any())]
    fn planning_rules_fighter_cover_works_across_maps_difficulties_and_any_rival_seat() {
        let (mut g, ai, cid, _, _) = bogota();
        g.difficulty = "emperor".into();
        g.game_speed = crate::setup::GameSpeed::Standard;
        g.map_script = crate::setup::MapScript::Continents;
        g.victory_conditions = crate::game::VictoryConditions::default();
        // Add another major seat as the hostile bomber threat.
        let rival = g.players.len();
        let mut extra = g.players[1].clone();
        extra.id = rival;
        g.players.push(extra);
        g.players[0].met.insert(rival);
        g.players[rival]
            .observed_diplomatic_state
            .insert(0, "DENOUNCED".into());
        for uid in g.player_unit_ids(1) {
            g.remove_unit(uid);
        }
        for _ in 0..2 {
            g.spawn_test_unit("bomber", rival, BOMBER_BASE);
        }
        // Wartime fighter cover also activates before Mobile SAM is unlocked.
        g.at_war.insert((0, rival));
        let mut frozen = ai.clone();
        frozen.set_rival_rules_frozen();
        assert!(!frozen.reserve_native_capital_fighter(&mut g.clone(), 0, None));

        assert!(ai.reserve_native_capital_fighter(&mut g, 0, None));
        assert_eq!(g.cities[&cid].queue.first(), Some(&fighter()));
        assert!(ai.native_capital_air_cover_queue_holds(&g, 0, cid, &fighter()));
    }
}
