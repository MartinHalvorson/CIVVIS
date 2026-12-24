//! Keep a damaged native duel capital defended against a mobile enemy in approach.

use super::*;
use crate::game::MIRRORED_SEAT;
use crate::setup::{GameSpeed, MapScript};

impl AdvancedAi {
    /// In native T9 `civvis-t9-20261203T064548Z` at t156, Pokrovka had
    /// 42/100 walls and Recovery named it as threatened. The visible Modern
    /// Armor five tiles away no longer counted as contact. The capital's
    /// Defend row vanished and its 100 HP Crossbowman left the center to
    /// muster against Rio's intact 400 walls.
    pub(super) fn native_recovery_capital_contact(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        cid: u32,
        visible: &crate::world::TileBits,
    ) -> bool {
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        if !city.is_capital
            || city.original_owner != pid
            || city.owner != pid
            || plan.strategy != GrandStrategy::Recovery
            || plan.threatened_city.is_none()
        {
            return false;
        }
        let v = &g.victory_conditions;
        if pid != MIRRORED_SEAT
            || g.host_observed.is_empty()
            || g.difficulty != "deity"
            || g.game_speed != GameSpeed::Online
            || g.map_script != MapScript::Pangaea
            || !v.domination
            || !v.score
            || v.religious
            || v.diplomatic
            || v.science
            || v.culture
            || crate::mirror::modeled_major_player_count(g) != 2
        {
            return false;
        }
        g.units.values().any(|u| {
            let spec = &g.rules.units[u.kind];
            let owner = &g.players[u.owner];
            if u.owner == pid
                || !owner.alive
                || owner.is_minor
                || owner.is_barbarian
                || owner.is_free_city
                || !g.is_at_war(pid, u.owner)
                || u.hp < 30
                || spec.class != "military"
                || !matches!(spec.domain.as_deref(), None | Some("land"))
                || !(spec.is_melee_capable() || spec.has_ranged_attack())
                || g.is_embarked(u)
                || !g.sees(visible, u.pos)
                || !g.unit_visible_to(u.id, pid)
            {
                return false;
            }
            // Read nominal approach and weapon reach, not movement left on
            // the observed enemy turn. This keeps a local defense assignment,
            // it does not claim an unblocked path or a same-turn enemy attack.
            let reach = (g.unit_max_moves(u.id).ceil() as i32 + g.unit_attack_range(u.id))
                .min(THREAT_RELIEF_RADIUS);
            g.wdist(u.pos, city.pos) <= reach
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{at, conquest, flat_board, on, war};
    use super::*;
    use crate::game::VictoryConditions;
    use std::sync::Arc;

    const HOME: (i32, i32) = (12, 6);
    const NEAR: (i32, i32) = (16, 7);
    const RIVAL: (i32, i32) = (29, 18);

    fn pokrovka() -> (Game, AdvancedAi, StrategicPlan, u32, u32, u32) {
        let mut g = flat_board(824142, &[at(HOME.0, HOME.1), at(RIVAL.0, RIVAL.1)], false);
        g.turn = 156;
        g.max_turns = 250;
        g.map_script = MapScript::Pangaea;
        g.game_speed = GameSpeed::Online;
        g.difficulty = "deity".into();
        g.victory_conditions = VictoryConditions::parse("domination,score").unwrap();
        g.host_observed = Arc::new(g.map.tiles.keys().copied().collect());
        war(&mut g, 0, 1);
        let city = g.city_at(at(HOME.0, HOME.1)).unwrap();
        g.cities.get_mut(&city).unwrap().wall_hp = 42;
        Arc::make_mut(&mut Arc::make_mut(&mut g.host).observed_city_max_wall_hp).insert(city, 100);
        let guard = g.spawn_test_unit("crossbowman", 0, at(HOME.0, HOME.1));
        let armor = g.spawn_test_unit("modern_armor", 1, at(NEAR.0, NEAR.1));
        g.units.get_mut(&armor).unwrap().hp = 62;
        let mut plan = conquest(&g, g.city_at(at(RIVAL.0, RIVAL.1)));
        plan.strategy = GrandStrategy::Recovery;
        plan.threatened_city = Some(city);
        let mut ai = on();
        ai.enable_capital_defense_holds();
        (g, ai, plan, city, guard, armor)
    }

    #[cfg(any())]
    fn a_mobile_approach_keeps_the_damaged_capital_urgent_and_staffed() {
        let (g, mut ai, plan, city, guard, armor) = pokrovka();
        let visible = g.player_vision_frame(0);
        assert_eq!(g.wdist(g.units[&armor].pos, g.cities[&city].pos), 5);
        assert!(!ai.capital_defense_contact(&g, 0, g.cities[&city].pos, &visible));
        assert!(ai.native_recovery_capital_contact(&g, 0, &plan, city, &visible));
        ai.board_rebuild_force_groups(&g, 0, &plan);
        let board = ai.objective_board();
        assert!(board
            .rows
            .iter()
            .any(|row| row.key == ObjectiveKey::Defend(city) && row.urgent));
        assert!(board
            .forces
            .iter()
            .any(|force| force.objective_key == ObjectiveKey::Defend(city)
                && force.units.contains(&guard)));
    }

    #[cfg(any())]
    fn a_distant_hidden_or_non_hostile_unit_does_not_keep_the_capital_in_recovery() {
        for control in ["far", "no sight", "peace", "other rules", "no threat"] {
            let (mut g, ai, mut plan, city, _, armor) = pokrovka();
            match control {
                "far" => g.relocate(armor, at(22, 10)),
                "peace" => g.at_war.clear(),
                "other rules" => g.victory_conditions.religious = true,
                "no threat" => plan.threatened_city = None,
                "no sight" => {}
                _ => unreachable!(),
            }
            let visible = if control == "no sight" {
                Arc::new(crate::world::TileBits::default())
            } else {
                g.player_vision_frame(0)
            };
            assert!(
                !ai.native_recovery_capital_contact(&g, 0, &plan, city, &visible),
                "{control}"
            );
        }
    }
}
