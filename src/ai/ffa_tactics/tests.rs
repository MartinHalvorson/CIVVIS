//! Constructed FFA positions. The defense and the opposing follow-up both
//! resolve through the ordinary action layer on a three-major league board.

use super::*;
use crate::game::{ActionGate, GameOptions};
use crate::setup::{BaseRuleset, TurnStructure};

const HOME: Pos = (1, 10);

fn board() -> (Game, u32) {
    let mut g = Game::new_with(GameOptions {
        base_ruleset: BaseRuleset::CplPractice,
        turn_structure: TurnStructure::Simultaneous,
        barbarians: false,
        handicap_exempt: (0..3).collect(),
        ..GameOptions::new(3, 36, 20, 42_452, 250, 0)
    });
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    for tile in g.map.tiles.values_mut() {
        *tile = crate::world::Tile::new(tile.pos);
        tile.terrain = crate::name!("grassland");
    }
    let capital = g.place_city(0, HOME, None);
    g.place_city(1, (13, 10), None);
    g.place_city(2, (25, 10), None);
    g.record_contact(0, 1);
    g.record_contact(0, 2);
    g.at_war.insert((0, 1));
    g.turn = 45;
    g.current = 0;
    (g, capital)
}

fn breach() -> (Game, u32, u32, u32) {
    let (mut g, cid) = board();
    g.cities.get_mut(&cid).unwrap().hp = 0;
    let shooter = g.spawn_test_unit("crossbowman", 0, HOME);
    let taker = g.spawn_test_unit("warrior", 1, (2, 10));
    g.units.get_mut(&taker).unwrap().hp = 33;
    (g, cid, shooter, taker)
}

fn holds_after_attack(mut g: Game, city: u32, taker: u32) -> bool {
    g.apply(0, &Action::EndTurn).unwrap();
    assert_eq!(g.current, 1);
    if g.units.contains_key(&taker) {
        g.apply(
            1,
            &Action::Attack {
                unit: taker,
                target: HOME,
            },
        )
        .unwrap();
    }
    g.cities[&city].owner == 0
}

#[cfg(any())]
fn one_order_denies_an_actual_capture_at_zero_city_health() {
    let (mut g, cid, shooter, taker) = breach();
    let decoy = g.spawn_test_unit("archer", 1, (0, 10));
    g.units.get_mut(&decoy).unwrap().hp = 1;
    assert!(!holds_after_attack(g.clone(), cid, taker));
    assert_eq!(
        defend(&mut g, 0, 1),
        DefenseReport {
            attempted: 1,
            applied: 1,
            refused: 0
        }
    );
    assert_eq!(
        g.log.last(),
        Some(&(
            0,
            Action::Ranged {
                unit: shooter,
                target: (2, 10)
            }
        ))
    );
    assert_eq!(g.units[&decoy].hp, 1);
    assert!(holds_after_attack(g, cid, taker));
}

#[cfg(any())]
fn an_unguarded_civilian_steps_into_shelter_before_a_mounted_raid() {
    for kind in ["settler", "builder"] {
        let (mut g, _) = board();
        let exposed = (2, 10);
        let civilian = g.spawn_test_unit(kind, 0, exposed);
        let raider = g.spawn_test_unit("horseman", 1, (4, 10));
        let raid = |mut end: Game| {
            end.apply(0, &Action::EndTurn).unwrap();
            end.apply(
                1,
                &Action::Move {
                    unit: raider,
                    to: (3, 10),
                },
            )
            .unwrap();
            end.apply(
                1,
                &Action::Move {
                    unit: raider,
                    to: exposed,
                },
            )
            .unwrap();
            end.units.get(&civilian).is_some_and(|u| u.owner == 0)
        };
        assert!(!raid(g.clone()), "{kind} must really be at risk");
        assert_eq!(defend(&mut g, 0, 1).applied, 1);
        assert_eq!(g.units[&civilian].pos, HOME);
        assert!(raid(g));
    }
}

#[cfg(any())]
fn a_guard_or_an_occupied_city_rules_out_the_retreat() {
    for (kind, pos) in [("warrior", (2, 10)), ("settler", HOME)] {
        let (mut g, _) = board();
        g.spawn_test_unit("builder", 0, (2, 10));
        g.spawn_test_unit("horseman", 1, (3, 10));
        g.spawn_test_unit(kind, 0, pos);
        assert_eq!(defend(&mut g, 0, 4), DefenseReport::default());
    }
}

#[cfg(any())]
fn fresh_observations_retarget_after_each_hit() {
    let (mut g, _, _, first) = breach();
    let second = g.spawn_test_unit("warrior", 1, (0, 10));
    g.units.get_mut(&second).unwrap().hp = 25;
    g.spawn_test_unit("crossbowman", 0, (2, 11));
    let before = g.log.len();
    assert_eq!(
        defend(&mut g, 0, usize::MAX),
        DefenseReport {
            attempted: 2,
            applied: 2,
            refused: 0
        }
    );
    assert_eq!(g.log.len(), before + 2);
    assert!(!g.units.contains_key(&first) && !g.units.contains_key(&second));
    assert_eq!(g.current, 0);
}

#[cfg(any())]
fn city_fire_kills_a_siege_gun_and_frees_the_garrison() {
    let (mut g, cid) = board();
    g.cities.get_mut(&cid).unwrap().wall_hp = 100;
    let archer = g.spawn_test_unit("archer", 0, HOME);
    let target = (3, 10);
    let gun = g.spawn_test_unit("catapult", 1, target);
    g.units.get_mut(&gun).unwrap().hp = 1;
    assert_eq!(defend(&mut g, 0, 4).applied, 1);
    assert_eq!(
        g.log.last(),
        Some(&(0, Action::CityStrike { city: cid, target }))
    );
    assert!(!g.units.contains_key(&gun));
    assert_eq!(g.units[&archer].attacks_left, 1);
}

#[cfg(any())]
fn inactive_controls_and_a_mandatory_capture_choice_leave_the_board_alone() {
    let (mut g, cid, _, _) = breach();
    let start = g.log.len();
    assert_eq!(defend(&mut g, 0, 0), DefenseReport::default());
    assert_eq!(defend(&mut g, 1, 4), DefenseReport::default());
    g.cities.get_mut(&cid).unwrap().captured_from = Some(1);
    assert_eq!(defend(&mut g, 0, 4), DefenseReport::default());
    g.cities.get_mut(&cid).unwrap().captured_from = None;
    g.at_war.clear();
    assert_eq!(defend(&mut g, 0, 4), DefenseReport::default());
    assert_eq!(g.log.len(), start);
}

#[cfg(any())]
fn never_seen_terrain_a_hidden_unit_and_the_game_die_do_not_change_the_opening() {
    let (g, _, _, _) = breach();
    let mut changed = g.clone();
    let far = g
        .map
        .tiles
        .keys()
        .copied()
        .find(|p| {
            g.wdist(*p, HOME) >= 7 && g.city_at(*p).is_none() && !g.players[0].explored.contains(p)
        })
        .unwrap();
    changed.map.tiles.get_mut(&far).unwrap().terrain = crate::name!("plains");
    let hidden = changed.spawn_test_unit("tank", 1, far);
    changed.rng = crate::rng::Rng::new(123_987);
    let seen = changed.player_decision_view(0);
    assert!(!seen.units.contains_key(&hidden));
    assert_eq!(
        g.player_decision_view(0).map.tiles[&far].terrain,
        seen.map.tiles[&far].terrain
    );
    let first = |mut game: Game| {
        assert_eq!(defend(&mut game, 0, 1).applied, 1);
        game.log.last().cloned()
    };
    assert_eq!(first(g), first(changed));
}

#[derive(Clone, Debug)]
struct Vanished(u32);

impl ActionGate for Vanished {
    fn refuses(&mut self, game: &mut Game, _: usize, _: &Action) -> Option<&'static str> {
        if game.units.contains_key(&self.0) {
            game.remove_unit(self.0);
            Some("the target has moved")
        } else {
            None
        }
    }

    fn clone_box(&self) -> Box<dyn ActionGate> {
        Box::new(self.clone())
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn into_any(self: Box<Self>) -> Box<dyn std::any::Any> {
        self
    }
}

#[cfg(any())]
fn a_refused_shot_spends_an_input_and_the_next_order_uses_a_new_view() {
    let (mut g, _, _, first) = breach();
    let second = g.spawn_test_unit("warrior", 1, (0, 10));
    g.units.get_mut(&second).unwrap().hp = 25;
    g.spawn_test_unit("crossbowman", 0, (2, 11));
    g.host_gate = Some(Box::new(Vanished(first)));
    let mut short = g.clone();
    assert_eq!(
        defend(&mut short, 0, 1),
        DefenseReport {
            attempted: 1,
            applied: 0,
            refused: 1
        }
    );
    assert_eq!(short.units[&second].hp, 25);
    assert_eq!(
        defend(&mut g, 0, 2),
        DefenseReport {
            attempted: 2,
            applied: 1,
            refused: 1
        }
    );
    assert!(!g.units.contains_key(&second));
}

#[cfg(any())]
fn four_attempts_are_a_hard_ceiling_even_with_targets_left() {
    let (mut g, cid) = board();
    g.cities.get_mut(&cid).unwrap().hp = 0;
    for (x, y) in crate::hex::DIRS {
        let target = g.spawn_test_unit("warrior", 1, (HOME.0 + x, HOME.1 + y));
        g.units.get_mut(&target).unwrap().hp = 1;
        g.spawn_test_unit("crossbowman", 0, (HOME.0 + 2 * x, HOME.1 + 2 * y));
    }
    assert_eq!(
        defend(&mut g, 0, usize::MAX),
        DefenseReport {
            attempted: 4,
            applied: 4,
            refused: 0
        }
    );
    assert_eq!(g.player_unit_ids(1).len(), 2);
}

#[cfg(any())]
fn two_archers_concentrate_fire_on_a_taker_they_cannot_kill_alone() {
    let (mut g, cid) = board();
    g.cities.get_mut(&cid).unwrap().hp = 0;
    g.spawn_test_unit("archer", 0, HOME);
    g.spawn_test_unit("archer", 0, (2, 11));
    let taker = g.spawn_test_unit("horseman", 1, (2, 10));
    g.units.get_mut(&taker).unwrap().hp = 40;
    let mut short = g.clone();
    assert_eq!(defend(&mut short, 0, 1).applied, 1);
    assert!(!holds_after_attack(short, cid, taker));
    assert_eq!(defend(&mut g, 0, 2).applied, 2);
    assert!(holds_after_attack(g, cid, taker));
}

#[cfg(any())]
fn a_coastal_capital_can_deny_a_naval_capture() {
    let (mut g, cid) = board();
    g.cities.get_mut(&cid).unwrap().hp = 0;
    g.spawn_test_unit("crossbowman", 0, HOME);
    let port = (2, 10);
    g.map.tiles.get_mut(&port).unwrap().terrain = crate::name!("coast");
    let galley = g.spawn_test_unit("galley", 1, port);
    g.units.get_mut(&galley).unwrap().hp = 10;
    assert!(!holds_after_attack(g.clone(), cid, galley));
    assert_eq!(defend(&mut g, 0, 1).applied, 1);
    assert!(holds_after_attack(g, cid, galley));
}

/// Replay only the commands a seat got in before the opposing capture.
/// Include management actions in the allowance for both plans.
fn prefix(start: &Game, armed: bool, budget: usize) -> Game {
    let mut plan = start.clone();
    let beginning = plan.log.len();
    if armed {
        let report = defend(&mut plan, 0, budget);
        assert_eq!(report.refused, 0);
    }
    if plan.log.len() - beginning < budget {
        let mut controller = crate::strategies::find("jack").unwrap().build();
        assert!(controller.uses_player_observation());
        controller.take_turn(&mut plan, 0);
    }
    let mut committed = start.clone();
    for (pid, action) in plan.log.since(beginning).take(budget) {
        if *action == Action::EndTurn {
            break;
        }
        assert_eq!(*pid, 0);
        committed.apply(0, action).unwrap();
    }
    committed
}

#[cfg(any())]
fn equal_opening_inputs_against_a_wounded_decoy_and_a_capital_rush() {
    let mut held = [0, 0];
    for (shooter, attacker, hp) in [
        ("archer", "warrior", 20),
        ("crossbowman", "horseman", 29),
        ("field_cannon", "knight", 34),
        ("field_cannon", "musketman", 27),
    ] {
        let (mut start, cid) = board();
        start.cities.get_mut(&cid).unwrap().hp = 0;
        start.spawn_test_unit(shooter, 0, HOME);
        let decoy = start.spawn_test_unit("catapult", 1, (-1, 10));
        start.units.get_mut(&decoy).unwrap().hp = 1;
        let taker = start.spawn_test_unit(attacker, 1, (2, 10));
        start.units.get_mut(&taker).unwrap().hp = hp;
        assert!(!holds_after_attack(start.clone(), cid, taker));
        for armed in [false, true] {
            let after = prefix(&start, armed, 1);
            eprintln!(
                "{shooter} against {attacker}, emergency={armed}, {:?}",
                after.log.last()
            );
            held[usize::from(armed)] += usize::from(holds_after_attack(after, cid, taker));
        }
    }
    eprintln!(
        "capitals held in four matched openings, ordinary {}, emergency {}",
        held[0], held[1]
    );
    assert_eq!(held[1], 4);
}

#[cfg(any())]
fn an_approaching_horseman_can_take_a_breached_city_this_turn() {
    let (mut g, cid) = board();
    g.cities.get_mut(&cid).unwrap().hp = 0;
    g.spawn_test_unit("crossbowman", 0, HOME);
    let horse = g.spawn_test_unit("horseman", 1, (3, 10));
    g.units.get_mut(&horse).unwrap().hp = 25;
    let mut idle = g.clone();
    idle.apply(0, &Action::EndTurn).unwrap();
    idle.apply(
        1,
        &Action::Move {
            unit: horse,
            to: (2, 10),
        },
    )
    .unwrap();
    idle.apply(
        1,
        &Action::Attack {
            unit: horse,
            target: HOME,
        },
    )
    .unwrap();
    assert_eq!(idle.cities[&cid].owner, 1);
    assert_eq!(defend(&mut g, 0, 1).applied, 1);
    assert!(!g.units.contains_key(&horse));
}

enum Turn {
    Defend,
    Try(Action),
    Pass,
}

impl crate::ai::Ai for Turn {
    fn take_turn(&mut self, g: &mut Game, pid: usize) {
        match self {
            Self::Defend => assert_eq!(defend(g, pid, 1).applied, 1),
            Self::Try(order) => g.apply(pid, order).unwrap(),
            Self::Pass => (),
        }
    }
}

fn cycle(g: &mut Game, first: Turn, second: Turn) {
    use crate::simultaneous::{step_cycle, SimultaneousCensus};
    let mut seats: Vec<_> = g.players.iter().map(|_| Turn::Pass).collect();
    seats[0] = first;
    seats[1] = second;
    let mut census = SimultaneousCensus::default();
    assert!(step_cycle(g, &mut seats, 1, &mut census));
    assert_eq!((census.planned, census.applied, census.dropped), (2, 1, 1));
}

#[cfg(any())]
fn simultaneous_commit_drops_the_opponents_planned_capture_if_the_guard_fires_first() {
    let (mut g, cid, _, taker) = breach();
    cycle(
        &mut g,
        Turn::Defend,
        Turn::Try(Action::Attack {
            unit: taker,
            target: HOME,
        }),
    );
    assert_eq!(g.cities[&cid].owner, 0);
    assert!(!g.units.contains_key(&taker));
}

#[cfg(any())]
fn simultaneous_commit_drops_our_shot_if_the_target_moves_first() {
    let (mut g, _) = board();
    let city = g.player_city_ids(1)[0];
    g.cities.get_mut(&city).unwrap().hp = 0;
    g.cities.get_mut(&city).unwrap().last_attacked = g.turn;
    g.spawn_test_unit("crossbowman", 1, (13, 10));
    let taker = g.spawn_test_unit("warrior", 0, (14, 10));
    g.units.get_mut(&taker).unwrap().hp = 33;
    let to = (15, 10);
    cycle(
        &mut g,
        Turn::Try(Action::Move { unit: taker, to }),
        Turn::Defend,
    );
    assert_eq!(g.units[&taker].pos, to);
    assert_eq!(g.units[&taker].hp, 33);
}

#[cfg(any())]
fn an_attacker_that_can_survive_after_recovery_outranks_a_siege_decoy() {
    let (mut g, cid) = board();
    g.cities.get_mut(&cid).unwrap().hp = 1;
    g.spawn_test_unit("archer", 0, HOME);
    let decoy = g.spawn_test_unit("catapult", 1, (-1, 10));
    g.units.get_mut(&decoy).unwrap().hp = 1;
    let enemy = g.spawn_test_unit("warrior", 1, (2, 10));
    // Find the edge of the current return blow, independent of leader bonuses.
    let healing = g.unit_heal_rate(enemy);
    let hp = (1..=100)
        .rev()
        .find(|&hp| {
            g.units.get_mut(&enemy).unwrap().hp = hp;
            let (attack, defense) = g.city_melee_exchange_strengths(enemy, cid).unwrap();
            let retaliation = low_blow(&g, defense, attack);
            hp <= retaliation && hp + healing > retaliation
        })
        .unwrap();
    let mut idle = g.clone();
    idle.apply(0, &Action::EndTurn).unwrap();
    assert!(idle.units[&enemy].hp > hp);
    idle.apply(
        1,
        &Action::Attack {
            unit: enemy,
            target: HOME,
        },
    )
    .unwrap();
    assert_eq!(idle.cities[&cid].owner, 1);
    assert_eq!(defend(&mut g, 0, 1).applied, 1);
    assert_eq!(g.units[&decoy].hp, 1);
    assert!(holds_after_attack(g, cid, enemy));
}

#[cfg(any())]
fn even_an_uncertain_stop_of_a_capture_outranks_an_easy_kill() {
    let (mut g, cid) = board();
    g.cities.get_mut(&cid).unwrap().hp = 8;
    g.spawn_test_unit("archer", 0, HOME);
    let decoy = g.spawn_test_unit("catapult", 1, (-1, 10));
    g.units.get_mut(&decoy).unwrap().hp = 1;
    let enemy = g.spawn_test_unit("knight", 1, (2, 10));
    assert_eq!(defend(&mut g, 0, 1).applied, 1);
    assert_eq!(g.units[&decoy].hp, 1);
    assert!(g.units[&enemy].hp < 100);
}
