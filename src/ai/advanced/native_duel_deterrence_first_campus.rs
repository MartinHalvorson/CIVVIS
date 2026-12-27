//! Let a heavily screened native capital use one deterrence slot for Writing's first Campus.

use super::*;

const MAX_CAMPUS_TURNS: f64 = 6.0;
#[allow(non_snake_case)]
#[inline(always)]
fn DEFENDER_HP() -> i32 { crate::ai::knobs::i(422, 65) }
const RESEARCH_PAYBACK_TURNS: u32 = 36;

impl AdvancedAi {
    /// Gaul–Germany t68: a walled capital with three healthy nearby Archers,
    /// a close melee screen and positive income offered a six-turn first
    /// Campus, but deterrence chose yet another one-turn Archer. The earlier
    /// t62 had a similar menu but active raiders at the door and a deficit.
    /// Only the deterrence writer trades a fresh Archer here; other claims
    /// and the final defence handoffs still decide their own priorities.
    pub(super) fn native_deterrence_first_campus(
        &self,
        g: &Game,
        pid: usize,
        rival: usize,
        cid: u32,
        plan: &StrategicPlan,
        unit: &Name,
    ) -> Option<(Item, f64)> {
        let v = &g.victory_conditions;
        if *unit != "archer"
            || pid != crate::game::MIRRORED_SEAT
            || g.host_observed.is_empty()
            || g.difficulty != "deity"
            || g.game_speed != crate::setup::GameSpeed::Online
            || g.map_script != crate::setup::MapScript::Pangaea
            || crate::mirror::modeled_major_player_count(g) != 2
            || !(v.domination && v.score)
            || v.science
            || v.culture
            || v.religious
            || v.diplomatic
            || !self.conquest_or_score_seat(g)
            || !g.has_met(pid, rival)
            || g.is_at_war(pid, rival)
            || plan.strategy == GrandStrategy::Recovery
            || plan.threatened_city.is_some()
            || g.max_turns.saturating_sub(g.turn) < RESEARCH_PAYBACK_TURNS
            || g.players[pid].gold_per_turn < 1.0
            || !g.observed_yield_adjustments.contains_key(&rival)
            || Self::capital_watch_city(g, pid) != Some(cid)
        {
            return None;
        }
        let city = &g.cities[&cid];
        let max_walls = *g.observed_city_max_wall_hp.get(&cid)?;
        if !city.queue.is_empty()
            || g.item_invested_production(cid, &Item::Unit { unit: *unit }) > 0.0
            || city.pop < 4
            || city.hp < 200
            || max_walls <= 0
            || city.wall_hp < max_walls
            || (city.last_attacked > 0
                && g.turn.saturating_sub(city.last_attacked)
                    <= hint_runs_the_claims::HINT_ATTACK_MEMORY())
            || g.player_city_ids(pid).iter().any(|id| {
                let city = &g.cities[id];
                g.city_has_district_family(city, crate::name!("campus"))
                    || city.queue.iter().any(|item| {
                        matches!(item, Item::District { district, .. } if g.district_family(*district) == "campus")
                    })
            })
        {
            return None;
        }
        let (own_science, rival_science) = (
            Self::seat_science_per_turn(g, pid),
            Self::seat_science_per_turn(g, rival),
        );
        if !own_science.is_finite()
            || !rival_science.is_finite()
            || rival_science < 2.0 * own_science.max(1.0)
            || rival_science - own_science < 12.0
            || Self::capital_watch_seen(g, pid, city.pos, 5)
                .next()
                .is_some()
        {
            return None;
        }
        let visible = g.player_vision_frame(pid);
        let mut ranged_posts = BTreeSet::new();
        let mut garrisoned = false;
        let mut screen = false;
        for u in g.units.values() {
            let distance = g.wdist_capped(city.pos, u.pos, 4);
            if distance > 4 {
                continue;
            }
            let spec = &g.rules.units[u.kind];
            if u.owner != pid {
                // A minor's hostile levy or a damaged barbarian inside this
                // ring still gets a vote. No inference from unseen tiles.
                if (Some(u.owner) == g.barb_pid || g.is_at_war(pid, u.owner))
                    && spec.class == "military"
                    && g.sees(&visible, u.pos)
                    && g.unit_visible_to(u.id, pid)
                {
                    return None;
                }
                continue;
            }
            if u.hp < DEFENDER_HP()
                || !Self::deterrence_land_unit(g, &u.kind)
                || spec.promotion_class == "recon"
                || g.is_embarked(u)
            {
                continue;
            }
            if spec.has_ranged_attack() && distance <= 3 {
                ranged_posts.insert(u.pos);
                garrisoned |= distance <= 1;
            }
            screen |= spec.is_melee_capable() && distance <= 2;
        }
        if ranged_posts.len() < 3 || !garrisoned || !screen {
            return None;
        }
        let campus = BasicAi::first_campus_item_with_budget(g, pid, cid, MAX_CAMPUS_TURNS)?;
        let turns = g.host_production_turns(cid, &campus)?;
        (turns > 0.0 && turns <= MAX_CAMPUS_TURNS).then_some((campus, turns))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{HostMenuEntry, VictoryConditions};
    use crate::rules::Yields;
    use std::sync::Arc;

    fn screened_capital() -> (Game, AdvancedAi, StrategicPlan, u32, Item, u32) {
        let mut g = Game::new_full(2, 40, 24, 95_344, 250, 0, true);
        g.units.clear();
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.hills = true;
            tile.feature = None;
            tile.resource = None;
        }
        let at = (19, 12);
        let cid = g.found_city_for(0, at, None);
        g.found_city_for(1, (28, 12), None);
        let city = g.cities.get_mut(&cid).unwrap();
        city.pop = 7;
        city.buildings.push(crate::name!("walls"));
        city.wall_hp = 100;
        city.queue.clear();
        city.production = 0.0;
        g.players[0]
            .techs
            .extend([crate::name!("pottery"), crate::name!("writing")]);
        g.players[0].met.insert(1);
        g.players[0].gold_per_turn = 6.0;
        g.difficulty = "deity".into();
        g.map_script = crate::setup::MapScript::Pangaea;
        g.game_speed = crate::setup::GameSpeed::Online;
        g.turn = 68;
        g.victory_conditions = VictoryConditions::parse("domination,score").unwrap();
        g.host_observed = Arc::new(g.map.tiles.keys().copied().collect());
        Arc::make_mut(&mut g.observed_city_max_wall_hp).insert(cid, 100);
        Arc::make_mut(&mut g.observed_yield_adjustments).insert(
            1,
            Yields {
                science: 100.0,
                ..Yields::default()
            },
        );
        g.spawn_test_unit("archer", 0, at);
        g.spawn_test_unit("archer", 0, (18, 12));
        let third = g.spawn_test_unit("archer", 0, (17, 12));
        g.spawn_test_unit("spearman", 0, (19, 13));
        let campus = BasicAi::first_campus_item(&g, 0, cid).unwrap();
        Arc::make_mut(&mut g.host_buildable)
            .entry(cid)
            .or_default()
            .insert(
                Game::production_block_key(&campus),
                HostMenuEntry {
                    cost: Some(65.0),
                    turns: Some(6.0),
                },
            );
        let ai = AdvancedAi::targeting(VictoryTarget::Domination);
        let plan = StrategicPlan {
            strategy: GrandStrategy::Expansion,
            target_player: Some(1),
            target_city: None,
            threatened_city: None,
            desired_cities: 10,
            assessed_turn: g.turn,
        };
        (g, ai, plan, cid, campus, third)
    }

    #[test]
    fn three_posted_shooters_and_intact_walls_can_skip_the_extra_archer() {
        let (g, ai, plan, cid, campus, _) = screened_capital();
        assert_eq!(
            ai.native_deterrence_first_campus(&g, 0, 1, cid, &plan, &crate::name!("archer")),
            Some((campus, 6.0))
        );
    }

    #[test]
    fn guardrails_preserve_real_defenders_and_committed_work() {
        let (g, ai, plan, cid, campus, third) = screened_capital();
        for case in [
            "major war",
            "raider",
            "border gun",
            "two shooters",
            "wounded shooter",
            "stacked shooter",
            "breach",
            "deficit",
            "threatened",
            "progress",
            "long quote",
            "other victory",
            "other unit",
            "no technology gap",
        ] {
            let (mut g, mut plan) = (g.clone(), plan.clone());
            let mut unit = crate::name!("archer");
            match case {
                "major war" => {
                    g.at_war.insert((0, 1));
                }
                "raider" => {
                    let barb = g.barb_pid.unwrap();
                    g.spawn_test_unit("warrior", barb, (21, 12));
                }
                "border gun" => {
                    g.spawn_test_unit("crossbowman", 1, (24, 12));
                }
                "two shooters" => {
                    g.remove_unit(third);
                }
                "wounded shooter" => {
                    g.units.get_mut(&third).unwrap().hp = 30;
                }
                "stacked shooter" => {
                    g.units.get_mut(&third).unwrap().pos = (18, 12);
                }
                "breach" => {
                    g.cities.get_mut(&cid).unwrap().wall_hp = 83;
                }
                "deficit" => {
                    g.players[0].gold_per_turn = -1.0;
                }
                "threatened" => {
                    plan.threatened_city = Some(cid);
                }
                "progress" => {
                    let archer = Item::Unit { unit };
                    g.cities
                        .get_mut(&cid)
                        .unwrap()
                        .production_progress
                        .insert(Game::item_progress_key(&archer), 8.0);
                }
                "long quote" => {
                    Arc::make_mut(&mut g.host_buildable)
                        .get_mut(&cid)
                        .unwrap()
                        .get_mut(&Game::production_block_key(&campus))
                        .unwrap()
                        .turns = Some(7.0);
                }
                "other victory" => {
                    g.victory_conditions.science = true;
                }
                "other unit" => {
                    unit = crate::name!("crossbowman");
                }
                "no technology gap" => {
                    Arc::make_mut(&mut g.observed_yield_adjustments)
                        .get_mut(&1)
                        .unwrap()
                        .science = 0.0;
                }
                _ => unreachable!(),
            }
            assert_eq!(
                ai.native_deterrence_first_campus(&g, 0, 1, cid, &plan, &unit),
                None,
                "{case}"
            );
        }
    }
}
