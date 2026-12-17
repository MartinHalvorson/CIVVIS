//! `stage-musters-out-of-reach`: while a train cannot yet close, its melee and
//! shooters muster out of the defenders' reach instead of waiting on the
//! staging ring. Over the 10-04/05 control runs 59% of the land soldiers we
//! lost died while their siege read Stage, 772 of them on the ring itself.

use super::tests::{plan_against, walled_city};
use super::*;

/// `staging-gun-reads-the-shared-danger`: two hostile Warriors reach a
/// staging gun's tile beside two of our soldiers. Each Warrior strikes once,
/// at one of the three; the unshared reading charges the gun both blows, the
/// shared one their split, never under the stronger single blow. Under the
/// gene the Stage step reads the shared one and the gun never holds further
/// out than it does today.
#[test]
fn a_staging_gun_reads_the_shared_danger_only_under_the_gene() {
    let mut outcomes = Vec::new();
    for gene in [false, true] {
        let (mut g, cid) = walled_city();
        let city = g.cities[&cid].pos;
        for tile in g.map.tiles.values_mut() {
            if tile.pos != city {
                tile.terrain = crate::name!("grassland");
                tile.feature = None;
                tile.hills = false;
            }
        }
        g.map_script = crate::setup::MapScript::Pangaea;
        g.turn = 30;
        g.at_war.insert((0, 1));
        let start = (city.0 - 8, city.1);
        let gun = g.spawn_unit("catapult", 0, start);
        for pos in g
            .nbrs(start)
            .into_iter()
            .filter(|pos| g.wdist(*pos, city) == 8)
            .take(2)
            .collect::<Vec<_>>()
        {
            g.spawn_unit("warrior", 0, pos);
        }
        g.spawn_unit("warrior", 1, (start.0 + 2, start.1));
        g.spawn_unit("warrior", 1, (start.0 + 2, start.1 - 1));
        let mut field = super::super::battle_planner::DangerField::with_reach(&g, 0, true);
        field.share(&g);
        let unshared = stage_gun_danger(&mut field, start, gun, false);
        let shared = stage_gun_danger(&mut field, start, gun, true);
        assert!(
            shared < unshared && unshared > 0.0,
            "fixture: shared {shared:.1} under unshared {unshared:.1}"
        );
        let view = CityView::of(&g, cid).unwrap();
        let plan = plan_against(&g, cid);
        let mut ai = AdvancedAi::new();
        ai.enable_siege_train();
        ai.enable_shared_danger();
        if gene {
            ai.enable_staging_gun_reads_the_shared_danger();
        }
        ai.siege_stage_step(&mut g, 0, gun, &view, &plan);
        outcomes.push(g.wdist(g.units[&gun].pos, city));
    }
    assert!(
        outcomes[1] <= outcomes[0],
        "the shared reading never holds a gun further out: {outcomes:?}"
    );
}

/// The readiness test reads the mustered train as it would stand on the
/// ring. Live King game 168 (civvis-20261005T222327Z) armed the gene with a
/// test that counted the mustered bill but read the breakers and the damage
/// budget within five tiles: with the whole train at the muster line
/// neither saw anyone, `no_breaker` held, and the sieges sat in Stage 172
/// siege-turns against 13 in Invest and Reduce.
fn mustered_train(with_breaker: bool) -> (Game, u32, AdvancedAi, ForceGroup, StrategicPlan) {
    let (mut g, cid) = walled_city();
    let city = g.cities[&cid].pos;
    for tile in g.map.tiles.values_mut() {
        if tile.pos != city {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
        }
    }
    g.map_script = crate::setup::MapScript::Pangaea;
    g.turn = 30;
    g.at_war.insert((0, 1));
    let spots = super::tests::at_distance(&g, cid, 7);
    let mut units: Vec<u32> = spots
        .iter()
        .take(3)
        .map(|pos| g.spawn_unit("modern_armor", 0, *pos))
        .collect();
    if with_breaker {
        units.push(g.spawn_unit("catapult", 0, spots[3]));
    }
    let group = ForceGroup {
        id: units[0],
        domain: ForceDomain::Land,
        units: units.clone(),
        anchor: g.units[&units[0]].pos,
        objective: city,
        focus_target: None,
        posture: super::super::ForcePosture::Advance,
        readiness: 1.0,
        local_strength_ratio: 2.0,
    };
    let plan = plan_against(&g, cid);
    let mut ai = AdvancedAi::new();
    ai.enable_siege_train();
    ai.enable_siege_needs_a_breaker();
    ai.enable_siege_positive_damage_budget();
    ai.force_groups.push(group.clone());
    ai.sieges.insert(
        cid,
        Siege {
            stage: SiegeStage::Stage,
            taker: None,
            entered: 29,
            assessed: 29,
            posts: BTreeMap::new(),
            short_since: None,
        },
    );
    (g, cid, ai, group, plan)
}

/// `invest-keeps-its-cavalry`: the turn's sieges are assessed before the
/// raid planner reads them, so a muster that closes this turn already reads
/// closed. Live Emperor game 228 sent three Horsemen out to raid beside
/// Ngulu Mapu the turn its muster closed. Off, the record stays last turn's.
#[test]
fn the_raids_read_this_turns_siege_under_the_gene() {
    for gene in [false, true] {
        let (g, cid, mut ai, _, plan) = mustered_train(true);
        let before = ai.sieges[&cid].assessed;
        assert!(before < g.turn, "fixture: last turn's record");
        if gene {
            ai.enable_invest_keeps_its_cavalry();
        }
        ai.assess_sieges_before_the_raids(&g, 0, &plan);
        if gene {
            assert_eq!(ai.sieges[&cid].assessed, g.turn);
        } else {
            assert_eq!(ai.sieges[&cid].assessed, before);
        }
    }
}
