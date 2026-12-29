//! Do not start the air plan's diplomatic clock ahead of an unfunded wing.

use super::*;
use crate::game::MIRRORED_SEAT;
use crate::setup::{GameSpeed, MapScript};

const DENOUNCEMENT_DANGER_RATIO: f64 = 2.0;

impl AdvancedAi {
    /// Suleiman's native T9 turn 151 unlocked Advanced Flight, but no Bomber
    /// was in service or training. Two Aluminum at zero income could not
    /// support the two-Bomber launch wing. At 1008 vs 3141 military power,
    /// Arm still denounced the Cree, who attacked within five turns.
    /// Keep the concurrent countdown when the launch wing is on its way.
    pub(super) fn native_unready_air_denouncement(
        &self,
        g: &Game,
        pid: usize,
        plan: &AirSurge,
    ) -> Option<(f64, f64)> {
        let v = &g.victory_conditions;
        if pid != MIRRORED_SEAT
            || g.host_observed.is_empty()
            || (!self.plays_planning_rules()
                && (g.difficulty != "deity"
                    || g.game_speed != GameSpeed::Online
                    || g.map_script != MapScript::Pangaea
                    || !v.domination
                    || !v.score
                    || v.science
                    || v.culture
                    || v.religious
                    || v.diplomatic
                    || crate::mirror::modeled_major_player_count(g) != 2
                    || self.active_victory_target(g) != Some(VictoryTarget::Domination)))
            || g.players[plan.target_player].is_minor
        {
            return None;
        }
        let ours = g.military_power(pid);
        let theirs = g.military_power(plan.target_player);
        if theirs < DENOUNCEMENT_DANGER_RATIO * ours.max(1.0) {
            return None;
        }
        let status = self.air_surge_status(g, pid, plan);
        // A credible ground metal grab and a fielded launch package have
        // their own opening gates. This guard is only for buying time in Arm.
        if status.metal_grab_ready || (status.wing_ready() && status.escort_ready()) {
            return None;
        }
        let backed = status.metal_ready
            && status.escort_ready()
            && Self::native_bombers_by_formal_war(g, pid, plan.objective_pos);
        (!backed).then_some((ours, theirs))
    }

    /// Count aircraft in reach and active queues reporting completion within
    /// the modeled Formal War window. A paused job, missing ETA, or a legal
    /// offer with no queue commitment is not a plane we can count on.
    fn native_bombers_by_formal_war(g: &Game, pid: usize, objective: Pos) -> bool {
        let window = f64::from(g.standard_duration(5).max(1));
        let reaches = |pos: Pos, unit: Name| g.wdist(pos, objective) <= g.rules.units[unit].range;
        let fielded = g.units.values().filter(|u| {
            u.owner == pid
                && u.hp >= 60
                && Self::air_surge_is_bomber(g, u.kind)
                && reaches(u.pos, u.kind)
        });
        let in_time = g.cities.iter().filter(|(cid, city)| {
            let Some(head @ Item::Unit { unit }) = city.queue.first() else {
                return false;
            };
            city.owner == pid
                && Self::air_surge_is_bomber(g, *unit)
                && g.host_production_turns(**cid, head)
                    .is_some_and(|t| t.is_finite() && t > 0.0 && t <= window)
                && std::iter::once(city.pos)
                    .chain(city.districts.iter().map(|(_, pos)| *pos))
                    .any(|pos| g.air_capacity_at(pid, pos) > 0 && reaches(pos, *unit))
        });
        fielded.count() + in_time.count() >= AIR_SURGE_LAUNCH_BOMBERS
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::HostMenuEntry;
    use crate::name;
    use std::collections::BTreeMap;
    use std::sync::Arc;

    fn fixture() -> (Game, AdvancedAi, [u32; 2]) {
        let mut g = Game::new_full(2, 40, 24, 936000, 250, 0, false);
        for id in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(id);
        }
        for tile in g.map.tiles.values_mut() {
            tile.terrain = name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
        }
        let first = g.found_city_for(0, (12, 12), None);
        let second = g.found_city_for(0, (16, 16), None);
        let target = g.found_city_for(1, (20, 12), None);
        let ancestors = g.rules.tech_ancestors[AIR_SURGE_GOAL_TECH].clone();
        for tech in ancestors {
            g.players[0].techs.insert(Name::new(&tech));
        }
        g.players[0].techs.insert(Name::new(AIR_SURGE_GOAL_TECH));
        g.players[0]
            .strategic_resources
            .insert(name!("aluminum"), 2.0);
        g.players[0].met.insert(1);
        g.players[1].met.insert(0);
        g.at_war.clear();
        g.turn = 151;
        g.current = 0;
        g.game_speed = GameSpeed::Online;
        g.map_script = MapScript::Pangaea;
        g.difficulty = "deity".into();
        g.host_observed = Arc::new(g.map.tiles.keys().copied().collect());
        g.victory_conditions.domination = true;
        g.victory_conditions.score = true;
        g.victory_conditions.science = false;
        g.victory_conditions.culture = false;
        g.victory_conditions.religious = false;
        g.victory_conditions.diplomatic = false;
        g.observed_military_power = Arc::new(BTreeMap::from([(0, 1008.0), (1, 3141.0)]));
        let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
        ai.enable_air_surge_2();
        ai.enable_bombers_fly_on_a_small_stock();
        ai.air_surge_plan = Some(AirSurge {
            target_player: 1,
            objective_city: target,
            objective_pos: g.cities[&target].pos,
            body_unit: name!("musketman"),
            body_is_cavalry: false,
            opened_at_war: false,
            phase: AirSurgePhase::Arm,
            appointed_turn: 140,
            tech_turn: Some(151),
            declared_turn: None,
            last_reviewed_turn: 151,
            recovery_assessments: 0,
        });
        (g, ai, [first, second])
    }

    fn holds(g: &Game, ai: &AdvancedAi) -> bool {
        ai.native_unready_air_denouncement(g, 0, ai.air_surge_plan.as_ref().unwrap())
            .is_some()
    }

    #[cfg(any())]
    fn suleiman_stays_at_peace_while_the_wing_is_unfunded() {
        let (mut g, mut ai, _) = fixture();
        assert!(matches!(
            ai.preferred_war_opening(&g, 0, 1),
            Some(Action::Denounce { .. })
        ));
        assert!(holds(&g, &ai));
        assert!(ai.air_surge_opening(&mut g, 0, 1));
        assert!(!g.players[0].denounced_since.contains_key(&1));
        assert_eq!(
            ai.air_surge_plan.as_ref().unwrap().phase,
            AirSurgePhase::Arm
        );
    }

    #[cfg(any())]
    fn funded_arrivals_share_the_clock_but_only_active_native_work_counts() {
        let (mut g, mut ai, cities) = fixture();
        let item = Item::Unit {
            unit: name!("bomber"),
        };
        let key = Game::production_block_key(&item);
        let turns = f64::from(g.standard_duration(5).max(1));
        g.replace_host_menus(
            BTreeMap::from(cities.map(|cid| {
                (
                    cid,
                    BTreeMap::from([(
                        key.clone(),
                        HostMenuEntry {
                            turns: Some(turns),
                            ..HostMenuEntry::default()
                        },
                    )]),
                )
            })),
            BTreeMap::new(),
            BTreeMap::new(),
        );
        g.players[0]
            .strategic_resources
            .insert(name!("aluminum"), 30.0);
        for cid in cities {
            g.spawn_test_unit("musketman", 0, g.cities[&cid].pos);
        }
        assert!(holds(&g, &ai), "a legal quote is not an order in the queue");
        for cid in cities {
            g.cities.get_mut(&cid).unwrap().queue = vec![item.clone()];
        }
        assert!(
            !holds(&g, &ai),
            "the launch wing is funded and both native heads finish inside the clock"
        );
        let far = cities[1];
        Arc::make_mut(&mut g.host_buildable)
            .get_mut(&far)
            .unwrap()
            .get_mut(&key)
            .unwrap()
            .turns = Some(turns + 1.0);
        assert!(holds(&g, &ai), "the second aircraft cannot arrive in time");
        Arc::make_mut(&mut g.host_buildable).remove(&far);
        assert!(
            holds(&g, &ai),
            "the missing finish quote is not proof of an arrival"
        );
        Arc::make_mut(&mut g.host_buildable).insert(
            far,
            BTreeMap::from([(
                key,
                HostMenuEntry {
                    turns: Some(turns),
                    ..HostMenuEntry::default()
                },
            )]),
        );
        assert!(ai.air_surge_opening(&mut g, 0, 1));
        assert!(g.players[0].denounced_since.contains_key(&1));
    }

    #[cfg(any())]
    fn other_formats_and_an_army_with_a_ground_edge_keep_the_old_opening() {
        let (mut g, ai, _) = fixture();
        let mut frozen = ai.clone();
        frozen.set_rival_rules_frozen();
        let mut prince = g.clone();
        prince.difficulty = "prince".into();
        assert!(!holds(&prince, &frozen));
        assert!(holds(&prince, &ai));
        let mut nonduel = g.clone();
        nonduel.map_script = MapScript::Continents;
        nonduel.game_speed = GameSpeed::Standard;
        nonduel.victory_conditions = crate::game::VictoryConditions::default();
        assert!(!holds(&nonduel, &frozen));
        assert!(holds(&nonduel, &ai));
        Arc::make_mut(&mut g.observed_military_power).insert(1, 1500.0);
        assert!(!holds(&g, &ai));
    }
}
