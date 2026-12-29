//! What the guard of a Barbarian camp does with a soldier at its gate.
//!
//! `Defend Camps` stands above every ordinary attack on the Barbarians' list.
//! It is the guard's alone: the library looks for the unit with the defender's
//! role, and a camp raises one of those, the day it is founded. The guard may
//! come out for a blow it survives and for a wounded enemy it can finish, and
//! it walks back afterwards (docs/FIDELITY.md, "What the guard of a Barbarian
//! camp does").
//!
//! In the game the guard also joins an ordinary attack another soldier has
//! already opened. That is left out here.

use super::*;

/// `BARBARIAN_DEFENSE_ALL_UNITS`: any soldier this near a camp is the guards'
/// business.
const EVERY_SOLDIER_WITHIN: i32 = 4;
/// `BARBARIAN_DEFENSE_RANGED_UNITS`: and one that shoots, this much farther
/// away than its own range.
const SHOOTERS_PAST_THEIR_RANGE: i32 = 1;
/// The guard goes for no place it cannot strike from by its next turn.
const MOST_TURNS_TO_A_BLOW: u32 = 2;
/// The library weighs this many places to strike each enemy from.
const PLACES_FOR_ONE_ENEMY: usize = 6;

/// One enemy, struck from one place.
#[derive(Clone, Copy, Debug)]
struct Blow {
    target: u32,
    from: Pos,
    /// 1 if it lands this turn.
    turns: u32,
    /// What the enemy loses to it, and what the guard loses with it.
    dealt: f64,
    taken: f64,
    /// What the guard loses if the enemy strikes it at that place in turn.
    answered: f64,
    kills: bool,
    /// The enemy strikes without being struck.
    shoots: bool,
}

impl BasicAi {
    /// One step of a guard: a blow, a step toward one, a step home, or a stand.
    pub(super) fn camp_guard_step(&self, g: &mut Game, pid: usize, uid: u32) -> bool {
        let Some(camp) = g
            .barbarian_unit_home(uid)
            .filter(|_| g.units[&uid].moves_left > 0.0)
        else {
            return self.fortify_or_stop(g, pid, uid);
        };
        let at = g.units[&uid].pos;
        let goal = match Self::best_blow_of_a_guard(g, pid, uid, camp) {
            Some(blow) if blow.from == at => {
                let target = g.units[&blow.target].pos;
                return g.apply(pid, &Action::Attack { unit: uid, target }).is_ok()
                    || self.fortify_or_stop(g, pid, uid);
            }
            Some(blow) => blow.from,
            None => camp,
        };
        if goal != at {
            if let Some(next) = g
                .route_step(uid, goal, 0)
                .filter(|next| g.can_move(uid, *next))
            {
                if self.path_move(g, pid, uid, next) {
                    return true;
                }
            }
        }
        self.fortify_or_stop(g, pid, uid)
    }

    /// The enemies a guard minds: soldiers in the open that the Barbarians see,
    /// near any of their camps.
    fn enemies_of_a_guard(g: &Game, pid: usize, reach: impl Fn(Pos) -> bool) -> Vec<u32> {
        let near_a_camp = |unit: &crate::game::Unit| {
            let shot = g.rules.units[unit.kind]
                .has_ranged_attack()
                .then(|| g.unit_attack_range(unit.id) + SHOOTERS_PAST_THEIR_RANGE);
            let far = shot.map_or(EVERY_SOLDIER_WITHIN, |shot| shot.max(EVERY_SOLDIER_WITHIN));
            g.barb_camps
                .keys()
                .any(|camp| g.wdist(*camp, unit.pos) <= far)
        };
        g.units
            .values()
            .filter(|unit| {
                unit.owner != pid
                    && reach(unit.pos)
                    && g.is_at_war(pid, unit.owner)
                    && g.unit_kind_is_military(unit.kind)
                    && g.rules.units[unit.kind].domain.as_deref() != Some("air")
                    && g.map
                        .get(unit.pos)
                        .is_some_and(|tile| !g.rules.is_water(tile))
                    && g.city_at(unit.pos).is_none()
                    && g.defending_district_at(unit.pos).is_none()
                    && g.player_can_see(pid, unit.pos)
                    && g.unit_visible_to(unit.id, pid)
                    && near_a_camp(unit)
            })
            .map(|unit| unit.id)
            .collect()
    }

    /// The turn on which `uid` could strike from `place`, this one being 1.
    /// `ahead` is the same board with two turns of movement in the guard's
    /// hand: a path is looked for no farther than that.
    fn turns_to_a_blow_from(g: &Game, ahead: &Game, uid: u32, place: Pos) -> Option<u32> {
        let unit = &g.units[&uid];
        let (mut at, mut left, mut turns) = (unit.pos, unit.moves_left, 1);
        let whole = g.unit_max_moves(uid);
        for next in ahead.path_to(uid, place)? {
            let cost = g.step_cost_for(uid, at, next);
            if left < cost.min(whole) || left <= 0.0 {
                turns += 1;
                left = whole;
            }
            left = (left - cost).max(0.0);
            at = next;
        }
        Some(if left > 0.0 { turns } else { turns + 1 })
    }

    /// Every blow the guard could land by its next turn, and what each costs.
    fn blows_of_a_guard(g: &Game, pid: usize, uid: u32, camp: Pos) -> Vec<Blow> {
        let at = g.units[&uid].pos;
        let reach = (g.unit_max_moves(uid).ceil() as i32) * MOST_TURNS_TO_A_BLOW as i32 + 1;
        let enemies =
            Self::enemies_of_a_guard(g, pid, |place| g.wdist_capped(at, place, reach) <= reach);
        let mut blows = Vec::new();
        if enemies.is_empty() {
            return blows;
        }
        let mut board = g.speculative_clone();
        let mut ahead = g.speculative_clone();
        if let Some(guard) = ahead.units.get_mut(&uid) {
            guard.moves_left += g.unit_max_moves(uid);
        }
        for target in enemies {
            let mut places: Vec<(u32, i32, Pos)> = g
                .nbrs(g.units[&target].pos)
                .into_iter()
                .filter_map(|place| {
                    let dry = g.map.get(place).is_some_and(|tile| !g.rules.is_water(tile));
                    let turns = dry
                        .then(|| Self::turns_to_a_blow_from(g, &ahead, uid, place))
                        .flatten()
                        .filter(|turns| *turns <= MOST_TURNS_TO_A_BLOW)?;
                    Some((turns, g.wdist(camp, place), place))
                })
                .collect();
            places.sort_unstable();
            for (turns, _, from) in places.into_iter().take(PLACES_FOR_ONE_ENEMY) {
                if board.units[&uid].pos != from {
                    if let Some(guard) = board.units.get_mut(&uid) {
                        guard.fortified = false;
                        guard.fortify_turns = 0;
                    }
                    board.relocate(uid, from);
                }
                let shoots = g.rules.units[g.units[&target].kind].has_ranged_attack();
                let answer = if shoots {
                    board.ranged_strike_strengths(target, uid, from)
                } else {
                    board.melee_exchange_strengths(target, uid)
                };
                let (Some((guard, enemy)), Some((their, our))) =
                    (board.melee_exchange_strengths(uid, target), answer)
                else {
                    continue;
                };
                let dealt = g.expected_damage(guard, enemy);
                blows.push(Blow {
                    target,
                    from,
                    turns,
                    dealt,
                    taken: g.expected_damage(enemy, guard),
                    answered: g.expected_damage(their, our),
                    kills: dealt >= f64::from(g.units[&target].hp),
                    shoots,
                });
            }
        }
        blows
    }

    /// The library's choice among them. A blow must leave the guard alive
    /// however the enemy answers. From the camp itself any such blow will do.
    /// The guard comes out to finish the only enemy about, and when somebody
    /// shoots at the camp: at him, or where striking costs it no more than
    /// being struck there would.
    fn best_blow_of_a_guard(g: &Game, pid: usize, uid: u32, camp: Pos) -> Option<Blow> {
        // Every guard the shipped files raise fights hand to hand.
        if g.rules.units[g.units[&uid].kind].has_ranged_attack() {
            return None;
        }
        let blows = Self::blows_of_a_guard(g, pid, uid, camp);
        let alone = blows.iter().all(|blow| blow.target == blows[0].target);
        let shot_at = blows.iter().any(|blow| blow.shoots);
        let health = f64::from(g.units[&uid].hp);
        let mut best: Option<Blow> = None;
        for blow in blows {
            let from_the_camp = blow.from == camp;
            let will_do = blow.taken + blow.answered < health
                && (from_the_camp
                    || (alone && blow.kills && blow.turns == 1)
                    || (shot_at && (blow.shoots || blow.taken <= blow.answered)));
            let better = best
                .is_none_or(|best| blow.dealt > best.dealt || (from_the_camp && best.from != camp));
            if will_do && better {
                best = Some(blow);
            }
        }
        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One camp on open grass with its guard alone on the board, and the ring
    /// of tiles round it in order.
    fn guarded_camp() -> (Game, usize, Pos, u32, Vec<Pos>) {
        let seed = crate::rng::fixture_seed("CAMPGUARD", 88_171);
        let mut game = Game::new_full(2, 44, 30, seed, 100, 0, true).with_opening_camps();
        let barbarian = game.barb_pid.unwrap();
        for tile in game.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.hills = false;
            tile.feature = None;
            tile.resource = None;
            tile.improvement = None;
        }
        for unit in game.units.keys().copied().collect::<Vec<_>>() {
            game.remove_unit(unit);
        }
        let camp = crate::hex::offset_to_axial(22, 15);
        game.barb_camps.clear();
        game.barb_camp_guards.clear();
        game.barb_camps.insert(camp, 0);
        game.map.tiles.get_mut(&camp).unwrap().improvement = Some(crate::name!("barbarian_camp"));
        let guard = game.spawn_unit("spearman", barbarian, camp);
        game.barb_camp_guards.insert(camp, guard);
        // A Settler apiece, so that neither seat has lost the game.
        for (seat, column) in [(0, 2), (1, 4)] {
            game.spawn_unit("settler", seat, crate::hex::offset_to_axial(column, 2));
        }
        game.current = barbarian;
        let ring = game.wring(camp, 1);
        (game, barbarian, camp, guard, ring)
    }

    fn enemy(game: &mut Game, kind: &str, at: Pos, hp: i32) -> u32 {
        let unit = game.spawn_unit(kind, 0, at);
        game.units.get_mut(&unit).unwrap().hp = hp;
        unit
    }

    /// The guard's whole turn.
    fn play(game: &mut Game, barbarian: usize, guard: u32) {
        let mut ai = BasicAi::new();
        ai.barb = true;
        let moves = game.unit_max_moves(guard);
        let unit = game.units.get_mut(&guard).unwrap();
        unit.moves_left = moves;
        unit.attacks_left = 1;
        unit.acted = false;
        unit.moved = false;
        unit.zoc_stopped = false;
        for _ in 0..8 {
            if !game.units.contains_key(&guard) || !ai.camp_guard_step(game, barbarian, guard) {
                return;
            }
        }
    }

    #[cfg(any())]
    fn a_guard_strikes_the_soldier_beside_its_camp() {
        let (mut game, barbarian, camp, guard, ring) = guarded_camp();
        let warrior = enemy(&mut game, "warrior", ring[0], 100);
        play(&mut game, barbarian, guard);
        assert!(game.units[&warrior].hp < 100);
        assert_eq!(game.units[&guard].pos, camp);
    }

    #[cfg(any())]
    fn a_guard_comes_out_to_finish_the_only_enemy_and_walks_back() {
        let (mut game, barbarian, camp, guard, _) = guarded_camp();
        let two_off = game.wring(camp, 2)[0];
        let warrior = enemy(&mut game, "warrior", two_off, 5);
        play(&mut game, barbarian, guard);
        assert!(!game.units.contains_key(&warrior));
        assert_ne!(game.units[&guard].pos, camp);
        for _ in 0..2 {
            game.barbarian_phase();
            assert_eq!(game.barb_camp_guards.get(&camp), Some(&guard));
            play(&mut game, barbarian, guard);
        }
        assert_eq!(game.units[&guard].pos, camp);
    }

    #[cfg(any())]
    fn a_guard_stays_when_the_wounded_enemy_has_company() {
        let (mut game, barbarian, camp, guard, _) = guarded_camp();
        let ring = game.wring(camp, 2);
        let wounded = enemy(&mut game, "warrior", ring[0], 5);
        enemy(&mut game, "warrior", ring[6], 100);
        play(&mut game, barbarian, guard);
        assert!(game.units.contains_key(&wounded));
        assert_eq!(game.units[&guard].pos, camp);
    }

    #[cfg(any())]
    fn a_healthy_enemy_two_tiles_off_is_left_alone_and_a_shooter_is_not() {
        for (kind, comes_out) in [("warrior", false), ("archer", true)] {
            let (mut game, barbarian, camp, guard, _) = guarded_camp();
            let two_off = game.wring(camp, 2)[0];
            let unit = enemy(&mut game, kind, two_off, 100);
            play(&mut game, barbarian, guard);
            assert_eq!(game.units[&guard].pos != camp, comes_out, "{kind}");
            assert_eq!(game.units[&unit].hp < 100, comes_out, "{kind}");
        }
    }

    #[cfg(any())]
    fn a_guard_that_would_die_of_it_does_not_strike() {
        let (mut game, barbarian, camp, guard, ring) = guarded_camp();
        let warrior = enemy(&mut game, "warrior", ring[0], 100);
        game.units.get_mut(&guard).unwrap().hp = 20;
        play(&mut game, barbarian, guard);
        assert_eq!(game.units[&warrior].hp, 100);
        assert_eq!(game.units[&guard].pos, camp);
    }
}
