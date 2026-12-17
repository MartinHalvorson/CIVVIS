use super::*;
use crate::ai::advanced::launcher_war_every_lane::{DIPLOMATIC_LAUNCHER_EDGE, LANE_LAUNCHER_EDGE};
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::game::Item;
use crate::name::Name;
use crate::reasoning::{Journal, Thought};
use crate::Pos;

const GENE: &str = "denial-war-needs-the-lane-edge";

/// Three majors, one city each, at peace and met: seat 0 denies, seat 1
/// races, seat 2 looks on. The science-denial fixture's board.
fn board() -> Game {
    let mut g = Game::new_full(3, 30, 20, 79_208, 250, 0, false);
    for pid in 0..3 {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .expect("each fixture major begins with a Settler");
        let position = g.units[&settler].pos;
        g.found_city_for(pid, position, None);
        for uid in g.player_unit_ids(pid) {
            g.remove_unit(uid);
        }
        // A treasury counts toward military power
        // (`MILITARY_TREASURY_SHARE`): enough for the deal, under the
        // powers each test pins.
        g.players[pid].gold = 300.0;
        g.players[pid].gold_per_turn = 10.0;
    }
    g.current = 0;
    g.turn = 60;
    g.at_war.clear();
    g.record_contact(0, 1);
    g.record_contact(0, 2);
    g
}

/// Seat 1 gets a seen Spaceport and a space race banked to the last turns.
fn racing_board() -> (Game, Pos) {
    let mut g = board();
    let cid = g.player_city_ids(1)[0];
    let centre = g.cities[&cid].pos;
    let pad = g.cities[&cid]
        .owned_tiles
        .iter()
        .copied()
        .find(|pos| {
            *pos != centre
                && g.map
                    .get(*pos)
                    .is_some_and(|tile| tile.district.is_none() && !g.rules.is_water(tile))
        })
        .expect("the fixture city owns a free land tile");
    let tile = g.map.tiles.get_mut(&pad).unwrap();
    tile.owner_city = Some(cid);
    tile.district = Some(crate::name!("spaceport"));
    tile.pillaged = false;
    tile.improvement = None;
    g.cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .insert(crate::name!("spaceport"), pad);
    g.players[0].explored.insert(pad);
    for project in [
        "launch_earth_satellite",
        "launch_moon_landing",
        "launch_mars_colony",
        "exoplanet_expedition",
    ] {
        let item = Item::Project {
            project: Name::new(project),
        };
        let cost = g.item_cost_for_city(1, cid, &item);
        g.cities
            .get_mut(&cid)
            .unwrap()
            .production_progress
            .insert(format!("project:{project}"), cost);
    }
    (g, pad)
}

fn set_power(g: &mut Game, ours: f64, theirs: f64) {
    std::sync::Arc::make_mut(&mut g.observed_military_power).extend([(0, ours), (1, theirs)]);
}

/// A `target` seat whose denial war on seat 1 every other gate admits: the
/// first pass's denunciation has run its clock and two Warriors stand beside
/// the pad. Our power is the weak live case, 454 against 1236.
fn war_ready(target: VictoryTarget) -> (Game, AdvancedAi) {
    let mut ai = AdvancedAi::targeting(target);
    let (mut g, pad) = racing_board();
    assert!(!ai.science_denial_war_diplomacy(&mut g, 0));
    g.turn += g.standard_duration(20);
    assert!(g.players[0].denounced_until[&1] > g.turn);
    let staging = g
        .wdisk(pad, 2)
        .into_iter()
        .find(|pos| {
            g.wdist(*pos, pad) == 2
                && g.map.get(*pos).is_some_and(|tile| !g.rules.is_water(tile))
                && g.city_at(*pos).is_none()
        })
        .expect("fixture has a reachable staging tile");
    g.spawn_test_unit("warrior", 0, staging);
    g.spawn_test_unit("warrior", 0, staging);
    set_power(&mut g, 454.0, 1236.0);
    (g, ai)
}

fn armed(mut ai: AdvancedAi) -> AdvancedAi {
    ai.base.journal = Journal::recording();
    ai
}

fn gene_lines(ai: &AdvancedAi) -> Vec<Thought> {
    ai.journal()
        .since(0)
        .thoughts
        .into_iter()
        .filter(|thought| thought.detail.contains(GENE))
        .collect()
}

fn denounced(g: &Game) -> bool {
    g.players[0]
        .denounced_until
        .get(&1)
        .is_some_and(|until| *until > g.turn)
}
