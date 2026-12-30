//! Compare the observed plan with real competing city orders.
use super::*;
use crate::game::{DuelTrades, GameOptions, Item};
use crate::setup::{BaseRuleset, GameSpeed, TurnStructure};
use crate::simultaneous::{
    step_observed_cycle, step_observed_cycle_with_limit, SimultaneousCensus,
};

const RIVAL: Pos = (11, 12);
const RACE: Pos = (14, 12);
const NEXT: Pos = (15, 12);
const EXISTING: Pos = (9, 12);

#[derive(Clone, Copy, Eq, PartialEq)]
enum Case {
    Withheld,
    Relocate,
    Expire,
    Moved,
    Returned,
    OutsideFfa,
}

#[derive(Clone)]
struct Opening {
    case: Case,
    settlers: [u32; 2],
}

impl Ai for Opening {
    fn fork(&self) -> Option<Box<dyn Ai + Send>> {
        Some(Box::new(self.clone()))
    }

    fn strategy_label(&self) -> Option<&'static str> {
        Some("opening")
    }

    fn uses_player_observation(&self) -> bool {
        true
    }

    fn take_turn(&mut self, v: &mut Game, pid: usize) {
        if !v.players[pid].is_major() {
            return;
        }
        let unit = self.settlers[pid];
        assert!(v.blocked_city_sites.contains(&EXISTING));
        if pid == 0 {
            assert!(!v.blocked_city_sites.contains(&RACE));
            assert!(!v.blocked_city_sites.contains(&RIVAL));
            if v.turn == 1 && self.case != Case::Withheld {
                v.apply(pid, &Action::FoundCity { unit }).unwrap();
            }
            return;
        }
        let held = matches!(self.case, Case::Relocate | Case::Expire) && (2..=5).contains(&v.turn);
        assert_eq!(v.blocked_city_sites.contains(&RACE), held);
        assert!(!v.blocked_city_sites.contains(&NEXT));
        match v.turn {
            1 => {
                if self.case == Case::Returned {
                    v.apply(pid, &Action::Move { unit, to: NEXT }).unwrap();
                }
                if matches!(self.case, Case::Moved | Case::Returned) {
                    v.apply(pid, &Action::Move { unit, to: RACE }).unwrap();
                }
                v.apply(pid, &Action::FoundCity { unit }).unwrap();
                // The cap can fall after FoundCity and before the build.
                let city = v.city_at(RACE).unwrap();
                let item = Item::Unit {
                    unit: crate::name!("builder"),
                };
                v.apply(pid, &Action::Produce { city, item }).unwrap();
            }
            2 if self.case == Case::Withheld => v.apply(pid, &Action::FoundCity { unit }).unwrap(),
            2 if self.case == Case::Relocate => {
                v.apply(pid, &Action::Move { unit, to: NEXT }).unwrap()
            }
            3 if self.case == Case::Relocate => v.apply(pid, &Action::FoundCity { unit }).unwrap(),
            _ => {}
        }
    }
}

// A required opener may already have spent the whole limit before
// handing control to the wrapped player.
struct First(Case, Box<dyn Ai + Send>);

impl Ai for First {
    fn take_turn(&mut self, v: &mut Game, pid: usize) {
        if pid == 1 && self.0 == Case::Withheld && v.turn == 1 {
            let tech = v.available_techs(pid)[0];
            v.apply(pid, &Action::Research { tech }).unwrap();
        }
        let before = v.blocked_city_sites.clone();
        self.1.take_turn(v, pid);
        assert_eq!(v.blocked_city_sites, before);
    }
}

fn table() -> Game {
    let mut g = Game::new_with(GameOptions {
        base_ruleset: BaseRuleset::CplPractice,
        turn_structure: TurnStructure::Simultaneous,
        speed: GameSpeed::Online.id().to_owned(),
        disaster_intensity: 0,
        barbarians: false,
        seat_cheat_levels: BTreeMap::from([(0, 0), (1, 0)]),
        ..GameOptions::new(2, 42, 28, 33021, 250, 0)
    });
    g.duel_trades = Some(DuelTrades::CplFfa);
    g.set_fog_memory(true);
    g.set_war_ledger(false);
    Arc::make_mut(&mut g.blocked_city_sites).insert(EXISTING);
    for pos in g.map.disk(RACE, 4) {
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        *tile = crate::world::Tile::new(pos);
        tile.terrain = crate::name!("grassland");
    }
    g
}

fn run(case: Case, turns: usize) -> (Game, SimultaneousCensus) {
    let mut g = table();
    if case == Case::OutsideFfa {
        g.duel_trades = Some(DuelTrades::RoyalRumble);
    }
    if case == Case::Returned {
        // A return trip over rail still leaves time to found.
        for pos in [RACE, NEXT] {
            g.map.tiles.get_mut(&pos).unwrap().road = 5;
        }
    }
    let start = if case == Case::Moved { NEXT } else { RACE };
    let settlers = [
        g.spawn_unit("settler", 0, RIVAL),
        g.spawn_unit("settler", 1, start),
    ];
    g.board_written();
    let limit = (!matches!(case, Case::Moved | Case::Returned)).then_some(NonZeroUsize::MIN);
    let mut ais = g
        .players
        .iter()
        .map(|_| {
            First(
                case,
                remember_refused_settlements(Box::new(Opening { case, settlers }), limit),
            )
        })
        .collect::<Vec<_>>();
    let mut c = SimultaneousCensus::default();
    for step in 0..turns {
        if case == Case::Expire && step == 1 {
            ais[1].1 = ais[1].1.fork().unwrap();
            assert!(ais[1].1.uses_player_observation());
            assert_eq!(ais[1].1.strategy_label(), Some("opening"));
        }
        assert!(match limit {
            Some(n) => step_observed_cycle_with_limit(&mut g, &mut ais, &mut c, n),
            None => step_observed_cycle(&mut g, &mut ais, &mut c),
        });
        assert_eq!(
            g.blocked_city_sites.iter().copied().collect::<Vec<_>>(),
            [EXISTING]
        );
    }
    (g, c)
}

#[test]
fn a_city_order_beyond_the_cap_is_still_available_next_turn() {
    let (g, c) = run(Case::Withheld, 2);
    assert_eq!((c.planned, c.applied, c.dropped), (2, 2, 0));
    assert_eq!(g.cities[&g.city_at(RACE).unwrap()].owner, 1);
}

#[test]
fn the_opening_cap_applies_even_if_the_next_turn_allows_more_inputs() {
    let mut g = table();
    let settlers = [
        g.spawn_unit("settler", 0, RIVAL),
        g.spawn_unit("settler", 1, RACE),
    ];
    g.board_written();
    let case = Case::Withheld;
    let schedule = |t: u32| NonZeroUsize::new(t as usize);
    let mut ais = g
        .players
        .iter()
        .map(|_| {
            First(
                case,
                remember_refused_settlements_on_schedule(
                    Box::new(Opening { case, settlers }),
                    schedule,
                ),
            )
        })
        .collect::<Vec<_>>();
    let mut counts = SimultaneousCensus::default();
    for turn in [1, 2] {
        assert_eq!(g.turn, turn);
        assert!(step_observed_cycle_with_limit(
            &mut g,
            &mut ais,
            &mut counts,
            schedule(turn).unwrap()
        ));
        if turn == 1 {
            assert!(g.city_at(RACE).is_none());
            ais[1].1 = ais[1].1.fork().unwrap();
        }
    }
    assert_eq!((counts.planned, counts.applied, counts.dropped), (2, 2, 0));
    assert_eq!(g.cities[&g.city_at(RACE).unwrap()].owner, 1);
}

#[test]
fn the_cap_keeps_the_refusal_and_the_next_site_is_immediately_available() {
    let (g, c) = run(Case::Relocate, 3);
    assert_eq!((c.planned, c.applied, c.dropped), (4, 3, 1));
    assert_eq!(g.cities[&g.city_at(NEXT).unwrap()].owner, 1);
    assert!(g.city_at(RACE).is_none());
}

#[test]
fn the_cooldown_expires_after_four_turns() {
    let (_, c) = run(Case::Expire, 6);
    assert_eq!((c.applied, c.dropped), (1, 1));
}

#[test]
fn a_move_before_the_city_order_gives_no_stationary_feedback() {
    for case in [Case::Moved, Case::Returned] {
        let (_, c) = run(case, 2);
        assert_eq!(c.dropped_by_kind.get("found_city"), Some(&1));
    }
}

#[test]
fn other_rules_do_not_use_memory_even_after_a_refusal() {
    let (_, c) = run(Case::OutsideFfa, 2);
    assert_eq!((c.applied, c.dropped), (1, 1));
}

#[test]
fn an_absent_relocated_or_different_settler_and_a_gap_give_no_feedback() {
    let mut g = table();
    let unit = g.spawn_unit("settler", 1, RACE);
    let other = g.spawn_unit("settler", 1, NEXT);
    g.turn = 3;
    let mut memory = Memory {
        previous: Some((1, 2)),
        sent: vec![(unit + 1000, RACE), (other, RACE), (unit, NEXT)],
        ..Memory::default()
    };
    memory.observe(&g, 1);
    assert!(memory.avoid.is_empty());
    memory.sent.push((unit, RACE));
    g.turn = 4;
    memory.observe(&g, 1);
    assert_eq!(memory.avoid.get(&RACE), Some(&7));
    let mut different = memory.clone();
    g.turn = 5;
    different.observe(&g, 0);
    assert!(different.avoid.is_empty());
    g.turn = 6;
    memory.observe(&g, 1);
    assert!(memory.avoid.is_empty());
}

#[test]
fn the_unredacted_or_nonplanning_board_never_supplies_feedback() {
    let mut g = table();
    let unit = g.spawn_unit("settler", 1, RACE);
    g.turn = 2;
    let controller = || Settlements {
        inner: Box::new(Opening {
            case: Case::OutsideFfa,
            settlers: [0, unit],
        }),
        limit: |_| Some(NonZeroUsize::MIN),
        memory: Memory {
            previous: Some((1, 1)),
            sent: vec![(unit, RACE)],
            ..Memory::default()
        },
    };
    let mut observed = g.player_decision_view(1);
    controller().take_turn(&mut observed, 1);
    g.log.track_creations();
    controller().take_turn(&mut g, 1);
}
