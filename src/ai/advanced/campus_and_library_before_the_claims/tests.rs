use super::*;
use crate::ai::industrial_zones::tests::producer_empire;
use crate::rules::Yields;
use std::sync::Arc;

fn calm_plan(g: &Game) -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 9,
        assessed_turn: g.turn,
        rush: false,
    }
}

fn university() -> Item {
    Item::Building {
        building: crate::name!("university"),
    }
}

/// The six-city empire of `producer_empire` with its Libraries standing and
/// Education in hand, every city making 15 Production (a University well
/// inside ten Online turns), its queue set by `heads`.
fn university_board() -> (Game, Vec<u32>, AdvancedAi, StrategicPlan) {
    let (mut g, ranked) = producer_empire("CAMPUSUNIVERSITYFIRST", 94_133, 1);
    for tech in ["education", "mathematics"] {
        g.players[0].techs.insert(Name::new(tech));
    }
    for cid in &ranked {
        let adjustment = Arc::make_mut(&mut g.observed_city_yield_adjustments)
            .remove(cid)
            .unwrap_or_default();
        let base = g.city_yields(*cid).production;
        Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
            *cid,
            Yields {
                production: 15.0 - base,
                ..adjustment
            },
        );
        assert_eq!(
            BasicAi::campus_building_item(&g, 0, *cid),
            Some(university()),
            "fixture: the University is buildable"
        );
        let turns = g.item_cost_for_city(0, *cid, &university()) / 15.0;
        assert!(
            AdvancedAi::campus_and_library_building(&g, 1, turns),
            "fixture: the University is {turns} turns away"
        );
    }
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_campus_building_claims_the_queue();
    ai.disable_near_done_work_finishes();
    let plan = calm_plan(&g);
    (g, ranked, ai, plan)
}

/// The University passes a wonder with nothing paid on a Domination seat,
/// but not on a Score seat, where a wonder is fifteen score. A wonder with
/// Production in keeps its queue on both.
#[test]
fn a_score_seat_keeps_its_wonder_ahead_of_the_university() {
    let (g, ranked, armed, _plan) = university_board();
    let cid = ranked[0];
    let wonder = Item::Wonder {
        wonder: crate::name!("pyramids"),
        pos: g.cities[&cid].pos,
    };
    let passes = |ai: &AdvancedAi, g: &Game| {
        ai.campus_and_library_passes(g, 0, cid, &wonder, ScienceFirstItem::University)
    };
    let mut domination = armed.clone();
    domination.victory_target = Some(VictoryTarget::Domination);
    let mut score = armed.clone();
    score.victory_target = Some(VictoryTarget::Score);
    assert!(passes(&domination, &g).is_some(), "an unpaid wonder waits");
    assert_eq!(passes(&score, &g), None, "a Score seat keeps its wonder");
    let mut paid = g.clone();
    paid.cities
        .get_mut(&cid)
        .unwrap()
        .production_progress
        .insert(Game::item_progress_key(&wonder), 20.0);
    assert_eq!(passes(&domination, &paid), None, "a started wonder");
    assert_eq!(passes(&score, &paid), None, "a started wonder");
}
