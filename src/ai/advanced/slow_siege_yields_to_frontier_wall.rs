//! In a threatened border town, finish a first wall before starting a slow offensive land gun.
//!
//! Rome–Phoenicia, Deity Online civvis-t9-20261203T195257Z: Durocortorum
//! entered war without walls or a nearby guard, and switched its Scout to a
//! quoted 34-turn Trebuchet instead of a seven-turn Wall. It raised the gun
//! after a later production change, but started Walls on t82 and fell on t89
//! with one turn left. Compare the original choice to a paid, legal defense
//! in the same city. A rear battery, a ready siege or a local defender is not
//! converted to walls, and this rule cannot interrupt a gun already building.

use super::{AdvancedAi, Game, Item};

#[allow(non_snake_case)]
#[inline(always)]
fn WALL_WINDOW() -> f64 { crate::ai::knobs::f(1830, 8.0) }
#[allow(non_snake_case)]
#[inline(always)]
fn MIN_GUN_TURNS() -> f64 { crate::ai::knobs::f(1028, 16.0) }
#[allow(non_snake_case)]
#[inline(always)]
fn RAID_LOOKAHEAD() -> f64 { crate::ai::knobs::f(1321, 4.0) }
#[allow(non_snake_case)]
#[inline(always)]
fn MAX_RAIDER_STEPS() -> usize { crate::ai::knobs::z(991, 12) }
#[allow(non_snake_case)]
#[inline(always)]
fn GUARD_RADIUS() -> i32 { crate::ai::knobs::i(778, 3) }
#[allow(non_snake_case)]
#[inline(always)]
fn FOE_POWER_RATIO() -> f64 { crate::ai::knobs::f(709, 1.75) }

impl AdvancedAi {
    /// A specialization of the armed capital/first-wall watch, not a general
    /// wall preference. Called only for a queue's already winning candidate.
    pub(super) fn wall_in_place_of_slow_siege(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        candidate: &Item,
    ) -> Option<(Item, f64, f64)> {
        if !self.capital_walls_before_the_surprise
            || !self.conquest_or_score_seat(g)
            || !Self::is_land_siege_production(g, candidate)
        {
            return None;
        }
        let city = g.cities.get(&cid)?;
        if city.is_capital || city.original_owner != pid || g.city_max_wall_hp(city) > 0 {
            return None;
        }
        // Do not displace a siege piece or a defender we have already put
        // into production. The Scout and other noncombat work the existing
        // scorer was about to interrupt remain banked under the ordinary rules.
        if city.queue.first().is_some_and(|head| {
            Self::is_land_siege_production(g, head) || Self::active_queue_answers_siege(g, head)
        }) || g.item_invested_production(cid, candidate) > 0.0
        {
            return None;
        }
        let wall = Item::Building {
            building: crate::name!("walls"),
        };
        let native = !g.host_observed.is_empty();
        let quote = |item| {
            let turns = if native {
                g.host_production_turns(cid, item)?
            } else {
                self.production_build_turns(g, pid, cid, item)
            };
            (turns.is_finite() && turns > 0.0).then_some(turns)
        };
        let siege_turns = quote(candidate)?;
        let wall_turns = quote(&wall)?;
        if wall_turns > WALL_WINDOW()
            || siege_turns < MIN_GUN_TURNS().max(wall_turns * 2.0)
            || !g.can_produce(pid, cid, &wall)
        {
            return None;
        }
        let power = g.military_power(pid).max(1.0);
        let foes = g
            .players
            .iter()
            .filter(|p| {
                p.id != pid
                    && p.alive
                    && p.is_major()
                    && g.is_at_war(pid, p.id)
                    && g.military_power(p.id) >= FOE_POWER_RATIO() * power
            })
            .map(|p| p.id)
            .collect::<Vec<_>>();
        if foes.is_empty() {
            return None;
        }
        if g.player_unit_ids(pid).into_iter().any(|uid| {
            let unit = &g.units[&uid];
            let spec = &g.rules.units[unit.kind];
            unit.hp >= 60
                && !g.is_embarked(unit)
                && spec.is_land_soldier()
                && g.wdist_capped(unit.pos, city.pos, GUARD_RADIUS()) <= GUARD_RADIUS()
        }) {
            return None;
        }
        let defense = g.city_strength(cid).max(0.0);
        let model_vision = (!native).then(|| g.player_vision_frame(pid));
        let approaching = g.units.values().any(|unit| {
            let spec = &g.rules.units[unit.kind];
            if !foes.contains(&unit.owner)
                || unit.hp < 60
                || g.is_embarked(unit)
                || spec.class != "military"
                || spec.promotion_class == "recon"
                || !spec.is_melee_capable()
                || !matches!(spec.domain.as_deref(), None | Some("land"))
                || g.unit_strength(unit, false) <= defense
                || g.wdist_capped(unit.pos, city.pos, MAX_RAIDER_STEPS() as i32)
                    > MAX_RAIDER_STEPS() as i32
                || !model_vision.as_ref().map_or_else(
                    || g.host_observed.contains(&unit.pos),
                    |vision| g.sees(vision, unit.pos),
                )
                || !g.unit_visible_to(unit.id, pid)
            {
                return false;
            }
            let reach = ((g.unit_max_moves(unit.id).max(1.0) * RAID_LOOKAHEAD()).floor() as usize)
                .min(MAX_RAIDER_STEPS());
            g.dry_road_steps(unit.id, city.pos, 1, reach)
                .contains_key(&unit.pos)
        });
        approaching.then_some((wall, wall_turns, siege_turns))
    }

    fn is_land_siege_production(g: &Game, item: &Item) -> bool {
        match item {
            Item::Unit { unit } | Item::Formation { unit, .. } => {
                let spec = &g.rules.units[unit];
                spec.siege && matches!(spec.domain.as_deref(), None | Some("land"))
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::advanced::{GrandStrategy, StrategicPlan};
    use crate::ai::VictoryTarget;
    use crate::game::{Action, HostMenuEntry, VictoryConditions};
    use std::sync::Arc;

    fn walls() -> Item {
        Item::Building {
            building: crate::name!("walls"),
        }
    }

    fn trebuchet() -> Item {
        Item::Unit {
            unit: crate::name!("trebuchet"),
        }
    }

    fn quote(game: &mut Game, city: u32, item: &Item, turns: f64) {
        Arc::make_mut(&mut game.host_buildable)
            .entry(city)
            .or_default()
            .insert(
                Game::production_block_key(item),
                HostMenuEntry {
                    cost: None,
                    turns: Some(turns),
                },
            );
    }

    fn board(native: bool) -> (Game, AdvancedAi, u32, u32, u32) {
        let seed = crate::rng::fixture_seed("FRONTIERWALL", 94_247);
        let mut g = Game::new(2, 40, 24, seed, 250, 0);
        for pid in [0, 1] {
            for unit in g.player_unit_ids(pid) {
                g.remove_unit(unit);
            }
        }
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = true;
            tile.improvement = None;
        }
        let capital = g.found_city_for(0, (7, 10), None);
        let city = g.found_city_for(0, (16, 11), None);
        g.found_city_for(1, (26, 12), None);
        g.game_speed = crate::setup::GameSpeed::Online;
        g.victory_conditions = VictoryConditions::parse("domination,score").unwrap();
        g.turn = 64;
        g.at_war.insert((0, 1));
        g.record_contact(0, 1);
        for tech in ["mining", "masonry", "military_engineering"] {
            g.players[0].techs.insert(tech.into());
        }
        let raider = g.spawn_test_unit("horseman", 1, (21, 11));
        g.spawn_test_unit("horseman", 1, (23, 11));
        g.spawn_test_unit("horseman", 1, (23, 13));
        g.spawn_test_unit("scout", 0, (20, 11));
        let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
        ai.enable_capital_walls_before_the_surprise();
        if native {
            g.host_observed = Arc::new(g.wdisk((19, 11), 9).into_iter().collect());
            for cid in [capital, city] {
                quote(&mut g, cid, &walls(), 7.0);
                quote(&mut g, cid, &trebuchet(), 34.0);
            }
            Arc::make_mut(&mut g.observed_city_strength).insert(city, 17.0);
        }
        (g, ai, capital, city, raider)
    }

    #[test]
    fn an_exposed_native_town_takes_the_seven_turn_wall_before_the_new_gun() {
        let (mut g, mut ai, _, city, _) = board(true);
        let scout = Item::Unit {
            unit: crate::name!("scout"),
        };
        quote(&mut g, city, &scout, 2.0);
        let c = g.cities.get_mut(&city).unwrap();
        c.queue.push(scout.clone());
        c.production = 9.0;
        assert_eq!(
            ai.wall_in_place_of_slow_siege(&g, 0, city, &trebuchet()),
            Some((walls(), 7.0, 34.0))
        );
        g.apply(
            0,
            &Action::Produce {
                city,
                item: walls(),
            },
        )
        .unwrap();
        assert_eq!(g.item_invested_production(city, &scout), 9.0);
        // On the next revealed turn a paid wall is ordinary useful work.
        // The general strategic governor must not replace it.
        g.turn += 1;
        g.cities.get_mut(&city).unwrap().production = 6.0;
        quote(&mut g, city, &walls(), 6.0);
        let plan = StrategicPlan {
            strategy: GrandStrategy::Conquest,
            target_player: Some(1),
            target_city: None,
            threatened_city: None,
            desired_cities: 2,
            assessed_turn: g.turn,
        };
        ai.advanced_production(&mut g, 0, &plan);
        assert_eq!(g.cities[&city].queue.first(), Some(&walls()));
        assert_eq!(g.item_invested_production(city, &walls()), 6.0);
    }

    #[test]
    fn a_ready_or_paid_gun_and_a_locally_guarded_city_keep_normal_choices() {
        let (g, ai, capital, city, _) = board(true);
        assert_eq!(
            ai.wall_in_place_of_slow_siege(&g, 0, capital, &trebuchet()),
            None
        );
        for case in [
            "fast gun",
            "paid gun",
            "local guard",
            "no war",
            "unseen",
            "no quote",
        ] {
            let mut g = g.speculative_clone();
            match case {
                "fast gun" => quote(&mut g, city, &trebuchet(), 11.0),
                "paid gun" => {
                    let c = g.cities.get_mut(&city).unwrap();
                    c.queue.push(trebuchet());
                    c.production = 13.0;
                }
                "local guard" => {
                    g.spawn_test_unit("archer", 0, (16, 11));
                }
                "no war" => g.at_war.clear(),
                "unseen" => {
                    g.host_observed = Arc::new(g.wdisk((16, 11), 3).into_iter().collect());
                }
                "no quote" => {
                    Arc::make_mut(&mut g.host_buildable).clear();
                }
                _ => unreachable!(),
            }
            assert_eq!(
                ai.wall_in_place_of_slow_siege(&g, 0, city, &trebuchet()),
                None,
                "{case}"
            );
        }
    }

    #[test]
    fn the_same_choice_uses_a_modeled_build_time_in_self_play() {
        let (mut g, ai, _, city, raider) = board(false);
        g.cities.get_mut(&city).unwrap().pop = 3;
        let owned = g.cities[&city].owned_tiles.clone();
        let center = g.cities[&city].pos;
        for pos in owned.into_iter().filter(|&pos| pos != center).take(2) {
            g.map.tiles.get_mut(&pos).unwrap().improvement = Some(crate::name!("mine"));
        }
        assert!(g.player_can_see(0, g.units[&raider].pos));
        let wall_turns = ai.production_build_turns(&g, 0, city, &walls());
        let siege_turns = ai.production_build_turns(&g, 0, city, &trebuchet());
        assert!(
            wall_turns <= WALL_WINDOW() && siege_turns >= MIN_GUN_TURNS(),
            "{wall_turns} / {siege_turns}"
        );
        assert_eq!(
            ai.wall_in_place_of_slow_siege(&g, 0, city, &trebuchet()),
            Some((walls(), wall_turns, siege_turns))
        );
    }
}
