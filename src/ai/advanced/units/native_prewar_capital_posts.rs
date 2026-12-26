//! Keep local shooters in range of the capital when a visible army can attack.

use super::*;

const GUN_RADIUS: i32 = 4;
const TAKER_RADIUS: i32 = 3;
const LOCAL_SHOOTER_RADIUS: i32 = 5;
const POST_RADIUS: i32 = 2;
const RIVAL_POWER_RATIO: f64 = 1.2;

impl AdvancedAi {
    /// Tyre, turn 60: two Archers marched south while a Catapult and
    /// three Men-at-Arms closed from the east. The Warrior in the center
    /// counted against the standing garrison. War came the next turn.
    /// Require a single rival capable of the assault. Two peaceful armies
    /// passing each other are not a siege.
    fn capital_column_closing(&self, g: &Game, pid: usize, cid: u32) -> bool {
        if g.players
            .iter()
            .any(|p| p.is_major() && g.is_at_war(pid, p.id))
        {
            return false;
        }
        let city = &g.cities[&cid];
        let defense = g.city_strength(cid);
        let mut approach = BTreeMap::<usize, (bool, usize)>::new();
        for enemy in Self::capital_watch_seen(g, pid, city.pos, GUN_RADIUS) {
            if enemy.hp < 50 || g.is_embarked(enemy) {
                continue;
            }
            let spec = &g.rules.units[enemy.kind];
            let gun = spec.siege && spec.bombard_strength + 10.0 >= defense;
            let taker = !spec.siege
                && spec.is_melee_capable()
                && !spec.has_ranged_attack()
                && spec.strength > defense
                && g.wdist(city.pos, enemy.pos) <= TAKER_RADIUS;
            if !gun && !taker {
                continue;
            }
            let (battery, count) = approach.entry(enemy.owner).or_default();
            *battery |= gun;
            *count += usize::from(taker);
        }
        approach.into_iter().any(|(rival, (gun, takers))| {
            takers > 0
                && (gun || (city.wall_hp <= 0 && takers >= 2))
                && !g.same_team(pid, rival)
                && !g.are_friends(pid, rival)
                && !g.are_allied(pid, rival)
                && g.peace_treaty_until(pid, rival).is_none()
                && g.military_power(rival) >= RIVAL_POWER_RATIO * g.military_power(pid).max(1.0)
        })
    }

    /// In the Shaka Deity replay, five Crossbows stayed alive but three
    /// walked beyond five tiles of Ulundi after the host showed a Bombard
    /// and Cuirassier on t107. Gitarja was Friendly but not in a treaty and
    /// declared on t109. The reserve does not need a city-loss clock to
    /// stop sending the two nearest shooters to routine errands.
    pub(super) fn native_prewar_capital_post(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
    ) -> Option<bool> {
        let (center, distance) = self.native_prewar_capital_post_owner(g, pid, uid)?;
        let next = (distance > POST_RADIUS)
            .then(|| g.route_step(uid, center, POST_RADIUS))
            .flatten()
            .filter(|&next| {
                g.wdist(next, center) < distance
                    && g.map.get(next).is_some_and(|tile| !g.rules.is_water(tile))
                    && g.can_move(uid, next)
            });
        // A blocked post is still claimed. If the legal approach does not
        // advance this frame, holding is better than letting a lower branch
        // send this shooter away on the very errand we meant to prevent.
        let acted = match next {
            Some(next) => self.base.path_move(g, pid, uid, next),
            None => self.base.fortify_or_stop(g, pid, uid),
        };
        if acted {
            think!(self.journal(), Military, Detail,
                "A local shooter keeps to the original capital";
                "a stronger rival has a visible assault force near the city and no treaty prevents a declaration";
                center);
        }
        Some(acted)
    }

    fn native_prewar_capital_post_owner(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
    ) -> Option<(Pos, i32)> {
        let duel = crate::mirror::modeled_major_player_count(g) == 2;
        if !duel && !self.capital_walls_before_the_surprise {
            return None;
        }
        let v = &g.victory_conditions;
        if duel
            && (pid != crate::game::MIRRORED_SEAT
                || g.host_observed.is_empty()
                || g.difficulty != "deity"
                || g.map_script != crate::setup::MapScript::Pangaea
                || g.game_speed != crate::setup::GameSpeed::Online
                || !v.domination
                || !v.score
                || v.science
                || v.culture
                || v.diplomatic
                || v.religious)
        {
            return None;
        }
        let cid = Self::capital_watch_city(g, pid)?;
        let capital = &g.cities[&cid];
        if capital.hp <= 0 || (duel && capital.wall_hp <= 0) {
            return None;
        }
        let center = capital.pos;
        let land_military = |spec: &crate::rules::UnitSpec| {
            spec.class == "military" && matches!(spec.domain.as_deref(), None | Some("land"))
        };
        let shooter = |unit: &crate::game::Unit| {
            let spec = &g.rules.units[unit.kind];
            if unit.owner != pid
                || unit.hp < 60
                || !land_military(spec)
                || spec.siege
                || spec.promotion_class == "recon"
                || spec.ranged_attack_strength() < 25.0
                || unit.linked_to.is_some()
                || (!duel
                    && (self.guard_is_reserved_for_civilian(unit.id)
                        || self.builder_guard_reserved(unit.id)
                        || g.city_at(unit.pos).is_some_and(|other| other != cid)))
                || g.is_embarked(unit)
            {
                return None;
            }
            let distance = g.wdist_capped(center, unit.pos, LOCAL_SHOOTER_RADIUS);
            (distance <= LOCAL_SHOOTER_RADIUS).then_some((distance, unit.id))
        };
        let key = shooter(g.units.get(&uid)?)?;
        // Tyre had an Archer on the east edge and two to the south. The
        // first took the opening hit. Keep the next two in supporting
        // range too. Preserve the two posts in the walled duel plan.
        let posts = if duel { 2 } else { 3 };
        if g.units
            .values()
            .filter_map(shooter)
            .filter(|k| *k < key)
            .take(posts)
            .count()
            == posts
        {
            return None;
        }
        if !duel {
            return self
                .capital_column_closing(g, pid, cid)
                .then_some((center, key.0));
        }
        if !g.has_met(pid, 1)
            || g.is_at_war(pid, 1)
            || g.are_friends(pid, 1)
            || g.are_allied(pid, 1)
            || g.peace_treaty_until(pid, 1).is_some()
            || g.military_power(1) < RIVAL_POWER_RATIO * g.military_power(pid).max(1.0)
        {
            return None;
        }
        let defense = g.city_strength(cid);
        let (mut gun, mut taker) = (false, false);
        for hostile in g.units.values().filter(|u| {
            u.owner == 1 && u.hp >= 50 && g.host_observed.contains(&u.pos) && !g.is_embarked(u)
        }) {
            let spec = &g.rules.units[hostile.kind];
            if !land_military(spec) || spec.promotion_class == "recon" {
                continue;
            }
            let distance = g.wdist_capped(center, hostile.pos, GUN_RADIUS);
            if spec.siege {
                gun |= distance <= GUN_RADIUS
                    && spec.bombard_strength >= 40.0
                    && spec.bombard_strength + 10.0 >= defense;
            } else {
                taker |=
                    distance <= TAKER_RADIUS && spec.is_melee_capable() && spec.strength > defense;
            }
            if gun && taker {
                break;
            }
        }
        if !gun || !taker {
            return None;
        }
        Some((center, key.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    const HOME: Pos = (14, 10);
    const GUN: Pos = (18, 10);

    fn ulundi() -> (Game, AdvancedAi, u32, u32, [u32; 3]) {
        capital(2)
    }

    fn capital(majors: usize) -> (Game, AdvancedAi, u32, u32, [u32; 3]) {
        let mut g = Game::new_full(majors, 40, 24, 61078, 250, 0, false);
        g.units.clear();
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.resource = None;
            tile.hills = false;
        }
        g.difficulty = "deity".into();
        g.map_script = crate::setup::MapScript::Pangaea;
        g.current = 0;
        g.turn = 107;
        g.game_speed = crate::setup::GameSpeed::Online;
        g.victory_conditions = crate::game::VictoryConditions::parse("domination,score").unwrap();
        g.host_observed = Arc::new(g.wdisk(HOME, 8).into_iter().collect());
        let cid = g.place_city(0, HOME, None);
        g.place_city(1, (26, 10), None);
        g.cities.get_mut(&cid).unwrap().wall_hp = 70;
        Arc::make_mut(&mut g.observed_city_strength).insert(cid, 49.0);
        Arc::make_mut(&mut g.observed_military_power).extend([(0, 917.0), (1, 1166.0)]);
        g.players[0].met.insert(1);
        g.players[1]
            .observed_diplomatic_state
            .insert(0, "FRIENDLY".into());
        let gun = g.spawn_test_unit("bombard", 1, GUN);
        let taker = g.spawn_test_unit("cuirassier", 1, (17, 10));
        let shooters = [
            g.spawn_test_unit("crossbowman", 0, (14, 11)),
            g.spawn_test_unit("crossbowman", 0, (14, 14)),
            g.spawn_test_unit("crossbowman", 0, (14, 15)),
        ];
        (
            g,
            AdvancedAi::targeting(VictoryTarget::Domination),
            gun,
            taker,
            shooters,
        )
    }

    #[test]
    fn archers_turn_back_before_the_catapult_arrives() {
        let (mut g, mut ai, gun, taker, [held, walking, other]) = capital(3);
        g.place_city(2, (30, 15), None);
        g.players[0].met.insert(2);
        g.victory_conditions = crate::game::VictoryConditions::default();
        let cid = g.city_at(HOME).unwrap();
        Arc::make_mut(&mut g.observed_city_strength).insert(cid, 26.0);
        Arc::make_mut(&mut g.observed_military_power).insert(1, 2400.0);
        g.units.get_mut(&gun).unwrap().kind = crate::name!("catapult");
        g.units.get_mut(&taker).unwrap().kind = crate::name!("man_at_arms");
        for uid in [held, walking, other] {
            g.units.get_mut(&uid).unwrap().kind = crate::name!("archer");
        }
        assert_eq!(ai.native_prewar_capital_post_owner(&g, 0, held), None);
        ai.enable_capital_walls_before_the_surprise();
        assert_eq!(
            ai.native_prewar_capital_post_owner(&g, 0, held),
            Some((HOME, 1))
        );
        assert_eq!(
            ai.native_prewar_capital_post_owner(&g, 0, other),
            Some((HOME, 5))
        );
        let fourth = g.spawn_test_unit("archer", 0, (13, 15));
        assert_eq!(ai.native_prewar_capital_post_owner(&g, 0, fourth), None);
        let before = g.units[&walking].pos;
        assert_eq!(
            ai.native_prewar_capital_post(&mut g, 0, walking),
            Some(true)
        );
        assert!(g.wdist(g.units[&walking].pos, HOME) < g.wdist(before, HOME));
    }

    #[test]
    fn the_reserve_leaves_another_city_its_garrison() {
        let (mut g, mut ai, _, _, [_, garrison, spare]) = capital(3);
        ai.enable_capital_walls_before_the_surprise();
        let at = g.units[&garrison].pos;
        g.place_city(0, at, None);
        assert_eq!(ai.native_prewar_capital_post_owner(&g, 0, garrison), None);
        assert_eq!(
            ai.native_prewar_capital_post_owner(&g, 0, spare),
            Some((HOME, 5))
        );
    }

    #[test]
    fn the_column_has_to_belong_to_one_rival_free_to_attack() {
        let (mut g, mut ai, gun, _, [held, ..]) = capital(3);
        ai.enable_capital_walls_before_the_surprise();
        g.players[0].met.insert(2);
        let on_post = |game: &Game| ai.native_prewar_capital_post_owner(game, 0, held).is_some();
        assert!(on_post(&g));
        for reason in [
            "split",
            "treaty",
            "other war",
            "friendship",
            "weak",
            "escort",
        ] {
            let mut c = g.clone();
            match reason {
                "split" => c.units.get_mut(&gun).unwrap().owner = 2,
                "treaty" => {
                    c.peace_treaties.insert((0, 1), c.turn + 5);
                }
                "other war" => {
                    c.at_war.insert((0, 2));
                }
                "friendship" => {
                    c.players[0].friends_until.insert(1, c.turn + 5);
                }
                "weak" => {
                    Arc::make_mut(&mut c.observed_military_power).insert(1, 500.0);
                }
                "escort" => {
                    let settler = c.spawn_test_unit("settler", 0, c.units[&held].pos);
                    c.units.get_mut(&held).unwrap().linked_to = Some(settler);
                }
                _ => unreachable!(),
            }
            assert!(!on_post(&c), "{reason}");
        }
    }

    #[test]
    fn a_pair_of_strong_melee_units_threatens_an_open_capital() {
        let (mut g, mut ai, gun, _, [held, ..]) = capital(3);
        ai.enable_capital_walls_before_the_surprise();
        g.units.remove(&gun);
        let on_post = |game: &Game| ai.native_prewar_capital_post_owner(game, 0, held).is_some();
        let cid = g.city_at(HOME).unwrap();
        g.cities.get_mut(&cid).unwrap().wall_hp = 0;
        assert!(!on_post(&g), "one passing unit");
        g.spawn_test_unit("cuirassier", 1, (17, 9));
        assert!(on_post(&g));
        g.cities.get_mut(&cid).unwrap().wall_hp = 70;
        assert!(!on_post(&g), "intact walls and no siege");
    }

    /// `stalled-conquest-takes-science` moves a quiet duel to Score, and a seat
    /// dealt a victory this lobby lacks holds no live target. The capital still
    /// decides the game.
    #[test]
    fn the_local_crossbows_stay_whatever_the_seat_aims_at() {
        let (g, mut ai, _, _, [held, _, _]) = ulundi();
        for target in [
            Some(VictoryTarget::Score),
            Some(VictoryTarget::Science),
            None,
        ] {
            ai.victory_target = target;
            assert_eq!(
                ai.native_prewar_capital_post_owner(&g, 0, held),
                Some((HOME, 1)),
                "{target:?}"
            );
        }
    }

    #[test]
    fn two_local_crossbows_keep_to_ulundi_while_the_friendly_army_closes() {
        let (mut g, ai, _, _, [held, walking, other]) = ulundi();
        assert!(!g.are_friends(0, 1));
        assert_eq!(
            ai.native_prewar_capital_post_owner(&g, 0, held),
            Some((HOME, 1))
        );
        assert_eq!(
            ai.native_prewar_capital_post_owner(&g, 0, walking),
            Some((HOME, 4))
        );
        assert_eq!(ai.native_prewar_capital_post_owner(&g, 0, other), None);
        let before = g.units[&walking].pos;
        assert_eq!(
            ai.native_prewar_capital_post(&mut g, 0, walking),
            Some(true)
        );
        let after = g.units[&walking].pos;
        assert!(g.wdist(after, HOME) < g.wdist(before, HOME));
        let hold_at = g.units[&held].pos;
        // The unit ladder treats false as the end of this unit's movement,
        // even when fortifying emits an engine order. Some owns the post.
        assert_eq!(ai.native_prewar_capital_post(&mut g, 0, held), Some(false));
        assert_eq!(g.units[&held].pos, hold_at);
        assert!(g.units[&held].fortified);
    }

    #[test]
    fn a_post_with_no_movement_left_does_not_reopen_routine_orders() {
        let (mut g, ai, _, _, [_, walking, _]) = ulundi();
        g.units.get_mut(&walking).unwrap().moves_left = 0.0;
        let before = g.units[&walking].pos;
        assert_eq!(
            ai.native_prewar_capital_post(&mut g, 0, walking),
            Some(false)
        );
        assert_eq!(g.units[&walking].pos, before);
    }

    #[test]
    fn actual_treaty_or_absence_of_the_visible_pair_releases_the_posts() {
        let (g, ai, gun, taker, [held, _, _]) = ulundi();
        for case in [
            "hidden gun",
            "no taker",
            "weak army",
            "friendship",
            "already at war",
            "immortal",
        ] {
            let mut c = g.clone();
            match case {
                "hidden gun" => {
                    Arc::make_mut(&mut c.host_observed).remove(&GUN);
                }
                "no taker" => c.remove_unit(taker),
                "weak army" => {
                    Arc::make_mut(&mut c.observed_military_power).insert(1, 1000.0);
                }
                "friendship" => {
                    c.players[0].friends_until.insert(1, c.turn + 5);
                }
                "already at war" => {
                    c.at_war.insert((0, 1));
                }
                "immortal" => c.difficulty = "immortal".into(),
                _ => unreachable!(),
            }
            assert_eq!(
                ai.native_prewar_capital_post_owner(&c, 0, held),
                None,
                "{case}"
            );
        }
        let mut distant = g.clone();
        distant.units.get_mut(&gun).unwrap().pos = (19, 10);
        assert_eq!(ai.native_prewar_capital_post_owner(&distant, 0, held), None);
    }

    #[test]
    fn a_wounded_shooter_does_not_take_a_post_from_a_healthy_one() {
        let (mut g, ai, _, _, [held, walking, other]) = ulundi();
        g.units.get_mut(&held).unwrap().hp = 59;
        assert_eq!(ai.native_prewar_capital_post_owner(&g, 0, held), None);
        assert!(ai
            .native_prewar_capital_post_owner(&g, 0, walking)
            .is_some());
        assert!(ai.native_prewar_capital_post_owner(&g, 0, other).is_some());
    }
}
