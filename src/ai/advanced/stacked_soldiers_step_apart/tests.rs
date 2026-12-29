use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::game::Game;
use crate::name;

/// A flat grassland board of `capitals.len()` empires, no rivers, every
/// starting unit cleared, the map explored and everyone met, nobody at war,
/// turn 15.
fn flat_board(seed: u64, capitals: &[Pos]) -> Game {
    let mut game = Game::new_full(capitals.len(), 36, 22, seed, 1_000, 0, false);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    game.barb_camps.clear();
    game.barb_naval_camps.clear();
    game.map.clear_rivers();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    for (pid, pos) in capitals.iter().enumerate() {
        game.found_city_for(pid, *pos, None);
    }
    for pid in 0..capitals.len() {
        for other in 0..capitals.len() {
            if pid != other {
                game.players[pid].met.insert(other);
            }
        }
        game.players[pid]
            .explored
            .extend(game.map.tiles.keys().copied());
    }
    game.at_war.clear();
    game.turn = 15;
    game.current = 0;
    game
}

fn at(col: i32, row: i32) -> Pos {
    crate::hex::offset_to_axial(col, row)
}

fn war(g: &mut Game, a: usize, b: usize) {
    g.at_war.insert((a.min(b), a.max(b)));
}

/// A unit with a new turn's movement and attack.
fn spawn(g: &mut Game, kind: &str, pid: usize, pos: Pos) -> u32 {
    let uid = g.spawn_test_unit(kind, pid, pos);
    let moves = g.unit_max_moves(uid);
    let unit = g.units.get_mut(&uid).unwrap();
    unit.moves_left = moves;
    unit.attacks_left = 1;
    unit.moved = false;
    unit.acted = false;
    uid
}

fn gene_on() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_stacked_soldiers_step_apart();
    ai.base.journal = crate::reasoning::Journal::recording();
    ai
}

/// Our capital at offset (10,10) and a rival's city at (28,10), every tile
/// within fourteen of our capital in sight.
fn board() -> (Game, Pos) {
    let home = at(10, 10);
    let mut g = flat_board(15, &[home, at(28, 10)]);
    let cid = g.city_at(home).expect("our capital");
    {
        let city = g.cities.get_mut(&cid).unwrap();
        city.is_capital = true;
        city.original_owner = 0;
    }
    g.host_observed = Arc::new(g.wdisk(home, 14).into_iter().collect());
    (g, home)
}

/// Every unit's (id, position, health, owner, movement): what a pass that did
/// nothing leaves unchanged.
fn board_print(g: &Game) -> Vec<(u32, Pos, i32, usize, i64)> {
    let mut out: Vec<(u32, Pos, i32, usize, i64)> = g
        .units
        .values()
        .map(|unit| {
            (
                unit.id,
                unit.pos,
                unit.hp,
                unit.owner,
                (unit.moves_left * 100.0).round() as i64,
            )
        })
        .collect();
    out.sort();
    out
}

/// The journal lines this gene wrote.
fn gene_lines(ai: &AdvancedAi) -> Vec<String> {
    ai.base
        .journal
        .since(u64::MAX)
        .thoughts
        .into_iter()
        .filter(|thought| thought.detail.contains("stacked-soldiers-step-apart:"))
        .map(|thought| format!("{} | {}", thought.headline, thought.detail))
        .collect()
}

/// Kraków, seat p2 of `hotseat-20261128T031456Z`, turn 15, moved onto this
/// board: Kraków's (12,36) is our (10,10), and the three barbarians the
/// turn's first frame showed at (14,35), (13,34) and (13,35) stand at the
/// same offsets from it. The Warrior that held the centre was at 84 health,
/// the one just trained at 100. Returns the board, the centre, the old and
/// the new Warrior and the barbarians' tiles.
fn krakow_turn_15() -> (Game, Pos, u32, u32, Vec<Pos>) {
    let (mut g, home) = board();
    war(&mut g, 0, 1);
    let old = spawn(&mut g, "warrior", 0, home);
    g.units.get_mut(&old).unwrap().hp = 84;
    let new = spawn(&mut g, "warrior", 0, home);
    let raiders = vec![at(12, 9), at(11, 8), at(11, 9)];
    for pos in &raiders {
        spawn(&mut g, "warrior", 1, *pos);
    }
    (g, home, old, new, raiders)
}

#[cfg(any())]
fn stacked_soldiers_step_apart_ships_off_and_is_registered() {
    opt_in_off_in_both_controllers("stacked-soldiers-step-apart", |ai| {
        ai.stacked_soldiers_step_apart
    });
}

#[cfg(any())]
fn off_the_two_warriors_on_krakow_stay_stacked() {
    let (mut g, home, old, new, _) = krakow_turn_15();
    let mut ai = AdvancedAi::new();
    ai.base.journal = crate::reasoning::Journal::recording();
    let before = board_print(&g);
    assert_eq!(ai.step_stacked_soldiers_apart(&mut g, 0), 0);
    assert_eq!(board_print(&g), before, "the gene off touches nothing");
    assert_eq!(g.units[&old].pos, home);
    assert_eq!(g.units[&new].pos, home);
    assert!(gene_lines(&ai).is_empty());
}

#[cfg(any())]
fn on_the_wounded_warrior_keeps_krakow_and_the_fresh_one_steps_away_from_the_raiders() {
    let (mut g, home, old, new, raiders) = krakow_turn_15();
    let mut ai = gene_on();
    assert_eq!(ai.step_stacked_soldiers_apart(&mut g, 0), 1);
    assert_eq!(
        g.units[&old].pos, home,
        "the wounded Warrior keeps the centre, where it heals"
    );
    let stand = g.units[&new].pos;
    assert_eq!(g.wdist(stand, home), 1, "the fresh one stands beside it");
    assert!(
        g.can_stop(old, home) && g.can_stop(new, stand),
        "nobody is stacked any more"
    );
    assert!(
        raiders.iter().all(|raider| g.wdist(stand, *raider) >= 2),
        "it does not step beside a raider: {stand:?} for {raiders:?}"
    );
    let lines = gene_lines(&ai);
    assert_eq!(lines.len(), 1, "{lines:#?}");
    assert!(
        lines[0].contains("steps off the tile it shared"),
        "{lines:#?}"
    );
    // Once apart there is nothing left to do.
    assert_eq!(ai.step_stacked_soldiers_apart(&mut g, 0), 0);
}

#[cfg(any())]
fn a_soldier_alone_or_beside_a_civilian_or_a_ship_is_no_stack() {
    let (mut g, home) = board();
    let warrior = spawn(&mut g, "warrior", 0, home);
    let mut ai = gene_on();
    assert_eq!(ai.step_stacked_soldiers_apart(&mut g, 0), 0, "one soldier");
    // A Builder is on the civilian layer.
    spawn(&mut g, "builder", 0, home);
    // A Galley in port is on the naval layer: make the tile west of the
    // centre sea so the port is a port.
    let sea = at(9, 10);
    g.map.tiles.get_mut(&sea).unwrap().terrain = name!("coast");
    spawn(&mut g, "galley", 0, home);
    let before = board_print(&g);
    assert_eq!(ai.step_stacked_soldiers_apart(&mut g, 0), 0);
    assert_eq!(board_print(&g), before);
    assert_eq!(g.units[&warrior].pos, home);
    assert!(gene_lines(&ai).is_empty());
}

#[cfg(any())]
fn a_soldier_with_no_movement_keeps_the_tile_and_the_fresh_one_steps() {
    let (mut g, home) = board();
    // The Warrior has spent its movement, so it keeps the centre although
    // the Spearman is the stronger: the Spearman, which can still step, goes.
    let warrior = spawn(&mut g, "warrior", 0, home);
    g.units.get_mut(&warrior).unwrap().moves_left = 0.0;
    let spear = spawn(&mut g, "spearman", 0, home);
    let mut ai = gene_on();
    assert_eq!(ai.step_stacked_soldiers_apart(&mut g, 0), 1);
    assert_eq!(g.units[&warrior].pos, home);
    assert_eq!(g.wdist(g.units[&spear].pos, home), 1);
}

fn qaraqorum() -> (Game, Pos, u32, u32, u32, [u32; 2]) {
    let (mut g, home) = board();
    g.turn = 149;
    g.difficulty = "deity".into();
    g.map_script = crate::setup::MapScript::Pangaea;
    g.game_speed = crate::setup::GameSpeed::Online;
    g.victory_conditions = crate::game::VictoryConditions::parse("domination,score").unwrap();
    war(&mut g, 0, 1);
    let warrior = spawn(&mut g, "warrior", 0, home);
    let tower = spawn(&mut g, "siege_tower", 0, home);
    g.units.get_mut(&warrior).unwrap().linked_to = Some(tower);
    g.units.get_mut(&tower).unwrap().linked_to = Some(warrior);
    let pike = spawn(&mut g, "pike_and_shot", 0, home);
    let infantry = [at(9, 10), at(10, 11)].map(|pos| spawn(&mut g, "line_infantry", 1, pos));
    (g, home, warrior, tower, pike, infantry)
}

#[cfg(any())]
fn linked_warrior_does_not_send_the_only_strong_defender_out_of_qaraqorum() {
    let (mut g, home, warrior, tower, pike, _) = qaraqorum();
    let mut ai = gene_on();
    assert_eq!(ai.step_apart_keeper(&g, &[warrior, pike]), warrior);
    assert_eq!(ai.step_stacked_soldiers_apart(&mut g, 0), 0);
    assert_eq!(g.units[&pike].pos, home);
    assert_eq!(g.units[&warrior].pos, home);
    assert_eq!(g.units[&tower].pos, home);
    assert_eq!(g.units[&warrior].linked_to, Some(tower));
    assert_eq!(g.units[&tower].linked_to, Some(warrior));
    assert!(gene_lines(&ai)
        .iter()
        .any(|line| line.contains("keeps the threatened capital's center")));
}

#[cfg(any())]
fn the_weaker_soldier_still_steps_when_it_is_free_to_go() {
    let (mut g, home, warrior, tower, pike, _) = qaraqorum();
    g.units.get_mut(&warrior).unwrap().linked_to = None;
    g.remove_unit(tower);
    let mut ai = gene_on();
    assert_eq!(ai.step_stacked_soldiers_apart(&mut g, 0), 1);
    assert_eq!(g.units[&pike].pos, home);
    assert_eq!(g.wdist(home, g.units[&warrior].pos), 1);
    assert!(g.can_stop(pike, home));
}

#[cfg(any())]
fn the_usual_keeper_rule_still_applies_without_a_confirmed_major_assault_on_this_profile() {
    let (fixture, home, warrior, tower, pike, attackers) = qaraqorum();
    for control in [
        "peace",
        "one raider",
        "fog",
        "standard speed",
        "non-capital",
    ] {
        let mut g = fixture.clone();
        let mut ai = gene_on();
        match control {
            "peace" => g.at_war.clear(),
            "one raider" => g.remove_unit(attackers[0]),
            "fog" => {
                let pos = g.units[&attackers[0]].pos;
                Arc::make_mut(&mut g.host_observed).remove(&pos);
            }
            "standard speed" => {
                ai.set_rival_rules_frozen();
                g.game_speed = crate::setup::GameSpeed::Standard;
            }
            "non-capital" => {
                let cid = g.city_at(home).unwrap();
                g.cities.get_mut(&cid).unwrap().is_capital = false;
            }
            _ => unreachable!(),
        }
        assert_eq!(ai.step_stacked_soldiers_apart(&mut g, 0), 1, "{control}");
        assert_eq!(g.units[&warrior].pos, home, "{control}");
        assert_eq!(g.units[&tower].pos, home, "{control}");
        assert_eq!(g.wdist(home, g.units[&pike].pos), 1, "{control}");
    }
}

#[cfg(any())]
fn the_stronger_soldier_keeps_the_tile_when_both_can_step() {
    let (mut g, home) = board();
    let warrior = spawn(&mut g, "warrior", 0, home);
    let spear = spawn(&mut g, "spearman", 0, home);
    let mut ai = gene_on();
    assert_eq!(ai.step_stacked_soldiers_apart(&mut g, 0), 1);
    assert_eq!(g.units[&spear].pos, home, "the Spearman keeps the centre");
    assert_eq!(g.wdist(g.units[&warrior].pos, home), 1);
}

#[cfg(any())]
fn a_civilians_guard_keeps_its_charge() {
    let (mut g, home) = board();
    let settler = spawn(&mut g, "settler", 0, home);
    let guard = spawn(&mut g, "warrior", 0, home);
    g.units.get_mut(&guard).unwrap().linked_to = Some(settler);
    let spear = spawn(&mut g, "spearman", 0, home);
    let mut ai = gene_on();
    assert_eq!(ai.step_stacked_soldiers_apart(&mut g, 0), 1);
    assert_eq!(
        g.units[&guard].pos, home,
        "the weaker guard keeps its Settler's tile"
    );
    assert_eq!(g.units[&settler].pos, home);
    assert_eq!(g.wdist(g.units[&spear].pos, home), 1);
}

#[cfg(any())]
fn two_soldiers_with_no_movement_stay_and_the_journal_says_so() {
    let (mut g, home) = board();
    for kind in ["warrior", "spearman"] {
        let uid = spawn(&mut g, kind, 0, home);
        g.units.get_mut(&uid).unwrap().moves_left = 0.0;
    }
    let mut ai = gene_on();
    let before = board_print(&g);
    assert_eq!(ai.step_stacked_soldiers_apart(&mut g, 0), 0);
    assert_eq!(board_print(&g), before);
    let lines = gene_lines(&ai);
    assert_eq!(lines.len(), 1, "{lines:#?}");
    assert!(lines[0].contains("stay stacked"), "{lines:#?}");
}

#[cfg(any())]
fn a_centre_ringed_by_our_own_soldiers_keeps_its_stack_and_says_so() {
    let (mut g, home) = board();
    spawn(&mut g, "warrior", 0, home);
    spawn(&mut g, "warrior", 0, home);
    for pos in g.nbrs(home).into_iter().collect::<Vec<_>>() {
        spawn(&mut g, "warrior", 0, pos);
    }
    let mut ai = gene_on();
    assert_eq!(ai.step_stacked_soldiers_apart(&mut g, 0), 0);
    assert_eq!(g.unit_ids_at(home).len(), 2);
    let lines = gene_lines(&ai);
    assert_eq!(lines.len(), 1, "{lines:#?}");
    assert!(
        lines[0].contains("0 tile(s) beside it are open"),
        "{lines:#?}"
    );
}

#[cfg(any())]
fn three_on_one_tile_leave_one() {
    let (mut g, home) = board();
    let units = [
        spawn(&mut g, "warrior", 0, home),
        spawn(&mut g, "warrior", 0, home),
        spawn(&mut g, "spearman", 0, home),
    ];
    let mut ai = gene_on();
    assert_eq!(ai.step_stacked_soldiers_apart(&mut g, 0), 2);
    assert_eq!(g.units[&units[2]].pos, home, "the Spearman keeps it");
    let stands: Vec<Pos> = units[..2].iter().map(|uid| g.units[uid].pos).collect();
    assert_ne!(stands[0], stands[1], "the two step onto different tiles");
    assert!(stands.iter().all(|stand| g.wdist(*stand, home) == 1));
}

#[cfg(any())]
fn stacked_builders_religious_units_and_host_great_people_step_apart_safely() {
    // 1. Two Builders on the capital: one stays, one steps safely off.
    let (mut g, home) = board();
    let b1 = spawn(&mut g, "builder", 0, home);
    let b2 = spawn(&mut g, "builder", 0, home);
    let mut ai = gene_on();
    assert_eq!(ai.step_stacked_soldiers_apart(&mut g, 0), 1);
    assert_eq!(g.units[&b1].pos, home);
    assert_eq!(g.wdist(g.units[&b2].pos, home), 1);
    assert!(g.can_stop(b1, g.units[&b1].pos) && g.can_stop(b2, g.units[&b2].pos));

    // Frozen rival chair stays bit-identical (soldiers only).
    let (mut fg, fhome) = board();
    spawn(&mut fg, "builder", 0, fhome);
    spawn(&mut fg, "builder", 0, fhome);
    let mut frozen = gene_on();
    frozen.set_rival_rules_frozen();
    assert_eq!(frozen.step_stacked_soldiers_apart(&mut fg, 0), 0);

    // 2. A Builder sharing the capital with a host-only Great Person steps off.
    let (mut gp_g, gp_home) = board();
    let builder = spawn(&mut gp_g, "builder", 0, gp_home);
    gp_g.great_person_plots.insert(gp_home, 0);
    let mut ai = gene_on();
    assert_eq!(ai.step_stacked_soldiers_apart(&mut gp_g, 0), 1);
    assert_eq!(gp_g.wdist(gp_g.units[&builder].pos, gp_home), 1);

    // 3. Two Missionaries stacked on a tile: wounded one stays, healthy one
    // steps off while avoiding rival Apostles.
    let (mut rel_g, rel_home) = board();
    rel_g.players[0].religion = Some("Buddhism".into());
    rel_g.players[1].religion = Some("Hinduism".into());
    let m1 = spawn(&mut rel_g, "missionary", 0, rel_home);
    rel_g.units.get_mut(&m1).unwrap().hp = 45;
    let m2 = spawn(&mut rel_g, "missionary", 0, rel_home);
    let rival_ap = at(12, 10);
    spawn(&mut rel_g, "apostle", 1, rival_ap);
    let mut ai = gene_on();
    assert_eq!(ai.step_stacked_soldiers_apart(&mut rel_g, 0), 1);
    assert_eq!(rel_g.units[&m1].pos, rel_home, "wounded Missionary stays");
    assert_eq!(rel_g.wdist(rel_g.units[&m2].pos, rel_home), 1);
    assert!(
        rel_g.wdist(rel_g.units[&m2].pos, rival_ap) > 2,
        "healthy Missionary avoids stepping within 2 tiles of rival Apostle"
    );

    // 4. Civilians refuse to step into an adjacent wartime raider's reach.
    let (mut danger_g, danger_home) = board();
    war(&mut danger_g, 0, 1);
    spawn(&mut danger_g, "builder", 0, danger_home);
    let mobile = spawn(&mut danger_g, "builder", 0, danger_home);
    for pos in danger_g.nbrs(danger_home).into_iter().collect::<Vec<_>>() {
        spawn(&mut danger_g, "warrior", 1, pos);
    }
    let mut ai = gene_on();
    assert_eq!(ai.step_stacked_soldiers_apart(&mut danger_g, 0), 0);
    assert_eq!(danger_g.units[&mobile].pos, danger_home);
}

/// An idle Great Person of the host shares the capital with a Settler: the
/// Settler stays inside. A Builder steps out, but not into the sea and not
/// where a Horseman four tiles off can take it.
#[cfg(any())]
fn no_settler_steps_out_and_no_builder_steps_into_reach_or_the_sea() {
    let (mut g, home) = board();
    let settler = spawn(&mut g, "settler", 0, home);
    g.great_person_plots.insert(home, 0);
    assert_eq!(gene_on().step_stacked_soldiers_apart(&mut g, 0), 0);
    assert_eq!(g.units[&settler].pos, home);

    // Two Settlers, one of them out of movement: the other stays as well.
    let (mut g, home) = board();
    let tired = spawn(&mut g, "settler", 0, home);
    g.units.get_mut(&tired).unwrap().moves_left = 0.0;
    let fresh = spawn(&mut g, "settler", 0, home);
    assert_eq!(gene_on().step_stacked_soldiers_apart(&mut g, 0), 0);
    assert_eq!(g.units[&fresh].pos, home);

    // One dry tile beside the capital, the sea on the other five.
    let shore = |g: &mut Game, home: Pos, dry: Pos| {
        for pos in g.nbrs(home) {
            if pos != dry {
                g.map.tiles.get_mut(&pos).unwrap().terrain = name!("coast");
            }
        }
        g.players[0].techs.insert(name!("sailing"));
        g.board_written();
    };
    let (mut g, home) = board();
    let dry = at(11, 10);
    shore(&mut g, home, dry);
    let builder = spawn(&mut g, "builder", 0, home);
    g.great_person_plots.insert(home, 0);
    assert_eq!(gene_on().step_stacked_soldiers_apart(&mut g, 0), 1);
    assert_eq!(g.units[&builder].pos, dry);

    // The same shore with a Horseman four tiles from the dry tile.
    let (mut g, home) = board();
    shore(&mut g, home, dry);
    war(&mut g, 0, 1);
    let raider = spawn(&mut g, "horseman", 1, at(15, 10));
    assert_eq!(g.wdist(g.units[&raider].pos, dry), 4);
    assert!(g.threat_reach(raider).into_iter().any(|pos| pos == dry));
    let builder = spawn(&mut g, "builder", 0, home);
    g.great_person_plots.insert(home, 0);
    let mut ai = gene_on();
    ai.enable_live_settler_capture_lessons();
    assert_eq!(ai.step_stacked_soldiers_apart(&mut g, 0), 0);
    assert_eq!(g.units[&builder].pos, home);
}

#[cfg(any())]
fn planning_rules_keeps_stronger_defender_in_threatened_capital_on_any_map_and_rival() {
    let (mut g, home) = board();
    g.difficulty = "emperor".into();
    g.map_script = crate::setup::MapScript::Continents;
    g.game_speed = crate::setup::GameSpeed::Standard;
    g.victory_conditions = crate::game::VictoryConditions::default();
    g.host_observed = std::sync::Arc::new(g.wdisk(home, 4).into_iter().collect());
    let rival = g.players.len();
    let mut extra = g.players[1].clone();
    extra.id = rival;
    g.players.push(extra);
    war(&mut g, 0, rival);

    // Immobile weak archer vs mobile strong tank stacked in our capital while
    // two enemy modern armors assault it (one adjacent).
    let archer = spawn(&mut g, "archer", 0, home);
    g.units.get_mut(&archer).unwrap().moves_left = 0.0;
    let tank = spawn(&mut g, "tank", 0, home);
    let nbrs = g.nbrs(home);
    spawn(&mut g, "modern_armor", rival, nbrs[0]);
    spawn(&mut g, "modern_armor", rival, (home.0 + 2, home.1));

    // Frozen rival follows legacy usual_keeper (immobile archer stays, tank steps out).
    let mut frozen_g = g.clone();
    let mut frozen = gene_on();
    frozen.set_rival_rules_frozen();
    assert_eq!(frozen.step_stacked_soldiers_apart(&mut frozen_g, 0), 1);
    assert_eq!(frozen_g.units[&archer].pos, home);
    assert_ne!(frozen_g.units[&tank].pos, home);

    // Planning seat keeps the much stronger Tank inside the threatened capital.
    let mut ai = gene_on();
    let _ = ai.step_stacked_soldiers_apart(&mut g, 0);
    assert_eq!(g.units[&tank].pos, home);
}
