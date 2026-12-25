use super::super::AdvancedAi;
use crate::ai::Ai;
use crate::game::Game;
use crate::reasoning::Journal;
use crate::setup::{GameSpeed, MapScript};
use crate::Pos;
use std::sync::Arc;

fn agent(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_engine_repairs();
    ai.enable_settler_never_idles();
    // Engine repairs apply the tournament ledger. Set both arms explicitly
    // so a promotion still exercises the native exception with the gene off.
    if gene {
        ai.enable_settler_fallback_takes_seen_ground();
    } else {
        ai.disable_settler_fallback_takes_seen_ground();
    }
    assert_eq!(ai.settler_fallback_takes_seen_ground, gene);
    ai
}

/// A one-player board seen in full, a capital founded where the Settler
/// stands, and the Settler still beside it.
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
    Arc::make_mut(&mut g.rules).enable_unknown_terrain();
    (g, settler)
}

/// Mark `pos` as a plot the seat has never seen, as the live mirror does:
/// unknown terrain the route planner may still cross.
fn fog(g: &mut Game, pos: Pos) {
    let tile = g.map.tiles.get_mut(&pos).unwrap();
    tile.terrain = crate::name!("unknown");
    tile.assumed_traversable = true;
}

/// Give the plots `reach` tiles from `site` these terrains, in turn.
fn ring(g: &mut Game, site: Pos, reach: i32, terrains: &[&str]) {
    for (at, pos) in g.wring(site, reach).into_iter().enumerate() {
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = terrains[at % terrains.len()].into();
        tile.assumed_traversable = tile.terrain == "unknown";
        tile.feature = None;
    }
}

#[cfg(any())]
fn fog_is_sea_when_the_nearest_ground_seen_is() {
    let (mut g, _) = board();
    let site = g
        .map
        .tiles
        .keys()
        .copied()
        .find(|&pos| g.wdisk(pos, 4).len() == 61)
        .unwrap();
    assert!(!AdvancedAi::fog_is_sea(&g, site), "a seen plot is no fog");
    fog(&mut g, site);
    let cases: [(i32, &[&str], bool); 13] = [
        (1, &["coast"], true),
        (1, &["coast", "unknown", "unknown"], true),
        (1, &["ocean", "unknown"], true),
        (1, &["grassland", "coast"], false),
        // Ocean never touches land.
        (1, &["grassland", "ocean"], true),
        (1, &["grassland", "unknown"], false),
        // Deeper fog is read by the nearest ring with anything seen in it.
        (2, &["coast"], true),
        (2, &["grassland", "ocean"], false),
        (3, &["ocean", "unknown"], true),
        (3, &["grassland"], false),
        (3, &["grassland", "coast"], false),
        // Four tiles off says nothing about it.
        (4, &["ocean"], false),
        (4, &["grassland"], false),
    ];
    for (reach, terrains, sea) in cases {
        for nearer in 1..reach {
            ring(&mut g, site, nearer, &["unknown"]);
        }
        ring(&mut g, site, reach, terrains);
        assert_eq!(
            AdvancedAi::fog_is_sea(&g, site),
            sea,
            "{reach}: {terrains:?}"
        );
    }
}

#[cfg(any())]
fn a_settler_is_not_sent_to_fog_that_is_sea() {
    let (mut g, uid) = board();
    // One legal site in reach, and it is fog.
    let site = agent(true)
        .exhaustion_legal_site(&g, 0, uid, 6, None, true)
        .unwrap();
    let others: Vec<Pos> = g.map.tiles.keys().copied().filter(|p| *p != site).collect();
    Arc::make_mut(&mut g.blocked_city_sites).extend(others);
    fog(&mut g, site);
    let named = |g: &Game, ground| {
        agent(true).exhaustion_legal_site_with_cache(
            g,
            0,
            uid,
            6,
            None,
            ground,
            &mut Default::default(),
        )
    };
    ring(&mut g, site, 1, &["grassland"]);
    assert_eq!(named(&g, super::Ground::NotSea), Some(site));
    ring(&mut g, site, 1, &["grassland", "ocean"]);
    assert_eq!(named(&g, super::Ground::Any), Some(site));
    assert_eq!(named(&g, super::Ground::NotSea), None);

    let mut ranked = vec![(site, 50.0)];
    let fogged = agent(true).exhaustion_fog_set_aside(&g, 0, &mut ranked);
    assert!(ranked.is_empty() && fogged.is_empty());
    let mut untouched = vec![(site, 50.0)];
    agent(false).exhaustion_fog_set_aside(&g, 0, &mut untouched);
    assert_eq!(untouched, vec![(site, 50.0)]);
}

#[cfg(any())]
fn the_stock_agent_starts_without_the_gene_and_the_toggles_are_twins() {
    assert!(!AdvancedAi::new().settler_fallback_takes_seen_ground);
    assert!(!AdvancedAi::legacy().settler_fallback_takes_seen_ground);
    let mut ai = AdvancedAi::new();
    ai.enable_settler_fallback_takes_seen_ground();
    assert!(ai.settler_fallback_takes_seen_ground);
    ai.disable_settler_fallback_takes_seen_ground();
    assert!(!ai.settler_fallback_takes_seen_ground);
}

/// Off, the ranked list keeps its unseen plots in place and the ranked tier
/// takes the unseen plot that ranks first; on, the unseen plots leave the
/// list in their order and the ranked tier takes the seen site.
#[cfg(any())]
fn the_ranked_tier_takes_its_seen_site_before_an_unseen_one() {
    let (mut g, settler) = board();
    let off = agent(false);
    let seen = off
        .exhaustion_legal_site(&g, 0, settler, 14, None, false)
        .expect("fixture: the open board offers a legal site");
    let unseen = g
        .wdisk(seen, 3)
        .into_iter()
        .filter(|pos| *pos != seen && off.base.valid_settle_site(&g, 0, *pos))
        .find(|pos| g.route_step(settler, *pos, 0).is_some())
        .expect("fixture: a second reachable legal plot");
    fog(&mut g, unseen);
    assert!(AdvancedAi::plot_is_unseen(&g, unseen));
    assert!(!AdvancedAi::plot_is_unseen(&g, seen));
    let listed = vec![(unseen, 40.0), (seen, 30.0)];

    let mut ranked = listed.clone();
    assert!(off.exhaustion_fog_set_aside(&g, 0, &mut ranked).is_empty());
    assert_eq!(ranked, listed, "off, the list is untouched");
    assert_eq!(
        off.exhaustion_ranked_site(&g, 0, settler, &mut ranked),
        Some((unseen, 40.0)),
        "off, the unseen plot that ranks first is taken"
    );

    let mut on = agent(true);
    let journal = Journal::recording();
    on.attach_journal(journal.handle());
    let mut ranked = listed.clone();
    let fogged = on.exhaustion_fog_set_aside(&g, 0, &mut ranked);
    assert_eq!(fogged, vec![(unseen, 40.0)]);
    assert_eq!(ranked, vec![(seen, 30.0)]);
    let taken = on.exhaustion_ranked_site(&g, 0, settler, &mut ranked);
    assert_eq!(taken, Some((seen, 30.0)));
    on.journal_fog_passed_over(&g, 0, settler, seen, Some(30.0), &fogged);
    let lines: Vec<_> = journal
        .since(0)
        .thoughts
        .into_iter()
        .filter(|t| t.headline == "Settler takes seen ground before the fog")
        .collect();
    assert_eq!(lines.len(), 1, "the passed-over plot is journalled once");
    assert!(lines[0].detail.contains(&format!("{unseen:?}")));
}

#[cfg(any())]
fn post_opening_native_deity_fallback_splits_fog_without_the_opt_in() {
    let (mut g, settler) = board();
    let ai = agent(false);
    let from = g.units[&settler].pos;
    let unseen = g.nbrs(from)[0];
    fog(&mut g, unseen);
    g.game_speed = GameSpeed::Online;
    g.map_script = MapScript::Continents;
    g.difficulty = "deity".into();
    let listed = vec![(unseen, 40.0), (from, 25.0)];

    g.turn = 80;
    assert!(
        !ai.exhaustion_prefers_seen_ground(&g, 0),
        "simulator is unchanged"
    );
    Arc::make_mut(&mut g.host_observed).insert(from);
    g.turn = 59;
    assert!(
        !ai.exhaustion_prefers_seen_ground(&g, 0),
        "opening is unchanged"
    );
    g.turn = 60;
    let mut ranked = listed;
    assert_eq!(
        ai.exhaustion_fog_set_aside(&g, 0, &mut ranked),
        vec![(unseen, 40.0)]
    );
    assert_eq!(ranked, vec![(from, 25.0)]);

    g.difficulty = "king".into();
    assert!(!ai.exhaustion_prefers_seen_ground(&g, 0));
    g.difficulty = "deity".into();
    g.game_speed = GameSpeed::Standard;
    assert!(!ai.exhaustion_prefers_seen_ground(&g, 0));
    g.game_speed = GameSpeed::Online;
    assert!(!ai.exhaustion_prefers_seen_ground(&g, 1));
}

/// A seen site that already ranked above every unseen plot passed nothing
/// over, so nothing is journalled; nor is anything with no unseen plot.
#[cfg(any())]
fn nothing_is_journalled_when_no_unseen_plot_was_passed_over() {
    let (mut g, settler) = board();
    let mut on = agent(true);
    let journal = Journal::recording();
    on.attach_journal(journal.handle());
    let seen = on
        .exhaustion_legal_site(&g, 0, settler, 14, None, true)
        .expect("fixture: a legal site");
    let unseen = g
        .wdisk(seen, 4)
        .into_iter()
        .find(|pos| *pos != seen && on.base.valid_settle_site(&g, 0, *pos))
        .expect("fixture: a second legal plot");
    fog(&mut g, unseen);
    on.journal_fog_passed_over(&g, 0, settler, seen, Some(50.0), &[(unseen, 40.0)]);
    on.journal_fog_passed_over(&g, 0, settler, seen, None, &[]);
    assert!(journal
        .since(0)
        .thoughts
        .iter()
        .all(|t| t.headline != "Settler takes seen ground before the fog"));
}

/// The legal-site tier over seen plots never names an unseen plot, and
/// still names a seen one while one is legal and reachable.
#[cfg(any())]
fn the_seen_legal_tier_passes_over_unseen_plots() {
    let (mut g, settler) = board();
    let ai = agent(true);
    let first = ai
        .exhaustion_legal_site(&g, 0, settler, 14, None, false)
        .expect("fixture: the open board offers a legal site");
    fog(&mut g, first);
    let seen = ai
        .exhaustion_legal_site(&g, 0, settler, 14, None, true)
        .expect("a seen legal site remains");
    assert_ne!(seen, first);
    assert!(!AdvancedAi::plot_is_unseen(&g, seen));
    assert!(ai.base.valid_settle_site(&g, 0, seen));
}

#[cfg(any())]
fn only_a_provisional_native_fog_march_rechecks_nearby_confirmed_land() {
    let (mut g, uid) = board();
    g.difficulty = "prince".into();
    let mut ai = agent(true);
    let here = g.units[&uid].pos;
    let target = g
        .wdisk(here, 9)
        .into_iter()
        .find(|pos| g.wdist(here, *pos) > 6 && ai.base.valid_settle_site(&g, 0, *pos))
        .unwrap();
    let check = |ai: &AdvancedAi, g: &Game, avoided| {
        ai.revealed_alternative_to_fog(g, 0, uid, target, avoided, &mut Default::default())
    };
    let mut known = g.clone();
    fog(&mut g, target);
    ai.settler_relaxed_targets.insert(uid, target);
    assert_eq!(check(&ai, &g, None), None);
    Arc::make_mut(&mut g.host_observed).insert(here);
    let site = check(&ai, &g, None).expect("the board still has nearby known ground");
    assert!(g.wdist(here, site) <= 6);
    assert!(!AdvancedAi::plot_is_unseen(&g, site));
    assert!(ai.base.valid_settle_site(&g, 0, site));
    ai.settler_capture_scars.insert(site, g.turn + 3);
    assert_ne!(check(&ai, &g, None), Some(site));
    ai.settler_capture_scars.clear();
    ai.settler_dead_sites
        .entry(uid)
        .or_default()
        .insert(site, g.turn + 3);
    assert_ne!(check(&ai, &g, None), Some(site));
    ai.settler_dead_sites.remove(&uid);
    assert_ne!(check(&ai, &g, Some(site)), Some(site));
    Arc::make_mut(&mut known.host_observed).insert(here);
    assert_eq!(check(&ai, &known, None), None);
    ai.settler_relaxed_targets.remove(&uid);
    assert_eq!(check(&ai, &g, None), None);
    ai.settler_relaxed_targets.insert(uid, target);
    ai.disable_settler_fallback_takes_seen_ground();
    assert_eq!(check(&ai, &g, None), None);
}

/// The whole fallback with the gene on, over a board where every other
/// plot five or more tiles from the capital is fog: whatever ranks, the
/// Settler is sent to seen ground while seen ground is legal and reachable.
/// With the gene off the same board is answered by the historical order,
/// which here may or may not reach into the fog; the two differ only where
/// it does.
#[cfg(any())]
fn the_fallback_sends_the_settler_to_seen_ground_first() {
    let (mut g, settler) = board();
    let home = g.units[&settler].pos;
    let plots: Vec<Pos> = g.map.tiles.keys().copied().collect();
    for pos in plots {
        if g.wdist(home, pos) >= 5 && (pos.0 + pos.1) % 2 == 0 {
            fog(&mut g, pos);
        }
    }
    let on = agent(true);
    let picked = on
        .settler_exhaustion_target(&g, 0, settler)
        .expect("seen ground remains legal and reachable");
    assert!(!AdvancedAi::plot_is_unseen(&g, picked));
    let off = agent(false);
    let historical = off.settler_exhaustion_target(&g, 0, settler);
    if historical.is_some_and(|site| !AdvancedAi::plot_is_unseen(&g, site)) {
        assert_eq!(Some(picked), historical, "seen either way: the same site");
    }
}
