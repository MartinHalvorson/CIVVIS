use super::super::AdvancedAi;
use super::EXHAUSTION_WORTHLESS_NEAR_TILES;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::ai::Ai;
use crate::game::Game;
use crate::reasoning::Journal;
use crate::Pos;

const TAG: &str = "exhaustion-refuses-the-far-worthless-site";

/// The fixtures block the host's plots this far around the Settler: past the
/// gene's reach, so every plot left beyond it is far, and far enough from the
/// capital that the isolation term weighs on it as well.
const STRANDED: i32 = EXHAUSTION_WORTHLESS_NEAR_TILES + 3;

fn agent(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_engine_repairs();
    ai.enable_settler_never_idles();
    if gene {
        ai.enable_exhaustion_refuses_the_far_worthless_site();
    } else {
        ai.disable_exhaustion_refuses_the_far_worthless_site();
    }
    ai
}

/// A one-player board seen in full, the capital founded where the Settler
/// stood, and the Settler still beside it. (The seen-ground fallback's
/// board.)
fn board() -> (Game, u32) {
    let mut g = Game::new_full(1, 30, 20, 91_347, 250, 0, false);
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| g.units[uid].kind == "settler")
        .unwrap();
    let home = g.units[&settler].pos;
    g.found_city_for(0, home, None);
    let explored: Vec<Pos> = g.map.tiles.keys().copied().collect();
    g.players[0].explored.extend(explored);
    (g, settler)
}

/// Every plot but a city's own, land or water, turns to bare flat snow, so
/// no site keeps a coast, a river or a yield to grow on: a far site's ring
/// reaches back over the near plots, so they are snow as well. Every plot
/// within `near` of the Settler is blocked by the host, except `keep`.
fn strand(g: &mut Game, settler: u32, near: i32, keep: Option<Pos>) {
    let from = g.units[&settler].pos;
    let continent = g.map.tiles[&from].continent;
    let plots: Vec<Pos> = g.map.tiles.keys().copied().collect();
    for pos in plots {
        if g.wdist(from, pos) <= near && Some(pos) != keep {
            std::sync::Arc::make_mut(&mut g.blocked_city_sites).insert(pos);
        }
        if g.city_at(pos).is_some() {
            continue;
        }
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = crate::name!("snow");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.river_edges = [false; 6];
        tile.riverside = false;
        tile.cliff_edges = [false; 6];
        tile.continent = continent;
    }
}

#[test]
fn the_gene_ships_off_and_is_registered() {
    opt_in_off_in_both_controllers(TAG, |ai| ai.exhaustion_refuses_the_far_worthless_site);
}

#[test]
fn a_far_plot_worth_nothing_is_refused_and_a_near_or_worthy_one_is_not() {
    let (g, settler) = board();
    let from = g.units[&settler].pos;
    let far = g
        .wdisk(from, EXHAUSTION_WORTHLESS_NEAR_TILES + 2)
        .into_iter()
        .find(|pos| g.wdist(from, *pos) == EXHAUSTION_WORTHLESS_NEAR_TILES + 1)
        .expect("a plot just past the reach");
    let near = g
        .wdisk(from, EXHAUSTION_WORTHLESS_NEAR_TILES)
        .into_iter()
        .find(|pos| g.wdist(from, *pos) == EXHAUSTION_WORTHLESS_NEAR_TILES)
        .expect("a plot at the edge of the reach");
    assert!(AdvancedAi::exhaustion_site_far_and_worthless(
        &g, from, far, 0.0
    ));
    assert!(AdvancedAi::exhaustion_site_far_and_worthless(
        &g, from, far, -90.5
    ));
    assert!(!AdvancedAi::exhaustion_site_far_and_worthless(
        &g, from, far, 0.5
    ));
    assert!(!AdvancedAi::exhaustion_site_far_and_worthless(
        &g, from, near, -90.5
    ));
}

/// With every plot near the Settler blocked and the far ground bare snow,
/// the last tier sends it across the board off; on, it refuses the far
/// worthless plots and returns none, so the stranded hold runs.
#[test]
fn the_last_tier_no_longer_sends_a_settler_far_to_worthless_ground() {
    let (mut g, settler) = board();
    strand(&mut g, settler, STRANDED, None);
    let from = g.units[&settler].pos;
    let off = agent(false);
    let site = off
        .exhaustion_legal_site(&g, 0, settler, 30, None, false)
        .expect("fixture: off, the last tier finds a far legal plot");
    assert!(g.wdist(from, site) > EXHAUSTION_WORTHLESS_NEAR_TILES);
    let worth = off.settle_value(&g, 0, site);
    assert!(
        worth <= 0.0,
        "fixture: the far snow plot is worth nothing ({worth:.1})"
    );

    let mut on = agent(true);
    let journal = Journal::recording();
    on.attach_journal(journal.handle());
    let picked = on.exhaustion_legal_site(&g, 0, settler, 30, None, false);
    assert!(
        picked.is_none_or(|pos| on.settle_value(&g, 0, pos) > 0.0),
        "on, no far worthless plot is taken: {picked:?}"
    );
    let lines: Vec<String> = journal
        .since(0)
        .thoughts
        .iter()
        .map(|thought| thought.detail.clone())
        .collect();
    assert!(lines.iter().any(|line| line.contains(TAG)), "{lines:?}");
}

/// A legal plot within reach stays a candidate however little it is worth.
#[test]
fn a_near_legal_plot_is_still_taken() {
    let (mut g, settler) = board();
    let from = g.units[&settler].pos;
    let off = agent(false);
    let keep = g
        .wdisk(from, 4)
        .into_iter()
        .filter(|pos| g.wdist(from, *pos) == 4 && off.base.valid_settle_site(&g, 0, *pos))
        .find(|pos| g.route_step(settler, *pos, 0).is_some())
        .expect("fixture: a reachable legal plot four tiles off");
    strand(&mut g, settler, STRANDED, Some(keep));
    let on = agent(true);
    assert_eq!(
        on.exhaustion_legal_site(&g, 0, settler, 30, None, false),
        Some(keep),
        "the near plot is kept"
    );
}
