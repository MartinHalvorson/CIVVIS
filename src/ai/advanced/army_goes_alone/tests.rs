use super::*;
use crate::ai::advanced::lane_takes_the_weak_neighbour::NeighbourCampaign;

const VICTORIES: [VictoryTarget; 6] = [
    VictoryTarget::Science,
    VictoryTarget::Culture,
    VictoryTarget::Diplomacy,
    VictoryTarget::Religion,
    VictoryTarget::Domination,
    VictoryTarget::Score,
];

fn board() -> Game {
    Game::new_full(3, 60, 40, 936_511, 250, 0, false)
}

fn war_plan() -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(7),
        threatened_city: None,
        desired_cities: 9,
        assessed_turn: 112,
    }
}

/// A seat on a neighbour campaign that will return to `lane`.
fn away_from(lane: VictoryTarget) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.neighbour_campaign = Some(NeighbourCampaign {
        civ: "China".to_string(),
        since: 112,
        cities: 4,
        at_war: true,
        lane,
    });
    ai
}

#[test]
fn a_campaign_leaves_the_seats_own_victory_at_home() {
    let g = board();
    for lane in [VictoryTarget::Culture, VictoryTarget::Science] {
        let mut ai = away_from(lane);
        let plan = war_plan();
        let home = ai.plan_at_home(&g, &plan);
        ai.at_home(&home, &plan, |ai, plan| {
            assert_eq!(ai.victory_target, Some(lane));
            let same_war = StrategicPlan {
                strategy: lane.strategy(),
                ..war_plan()
            };
            assert_eq!(*plan, same_war);
        });
        assert_eq!(ai.victory_target, Some(VictoryTarget::Domination), "after");
    }
}

/// The idle army's Conquest plan leaves the victory target alone, so only the
/// plan has to change.
#[test]
fn a_war_for_a_spare_city_leaves_it_at_home_too() {
    let g = board();
    for lane in VICTORIES {
        let ai = AdvancedAi::targeting(lane);
        assert_eq!(ai.plan_at_home(&g, &war_plan()), None, "another war");
        ai.takes_a_spare_city.set(true);
        let builds_for_it = matches!(
            lane,
            VictoryTarget::Science | VictoryTarget::Culture | VictoryTarget::Diplomacy
        );
        let home = ai.plan_at_home(&g, &war_plan());
        assert_eq!(
            home.map(|(victory, plan)| (victory, plan.strategy)),
            builds_for_it.then(|| (lane, lane.strategy())),
            "{}",
            lane.as_str()
        );
    }
}

#[test]
fn every_other_plan_is_the_whole_empires() {
    let g = board();
    let mut ai = away_from(VictoryTarget::Culture);
    for strategy in [
        GrandStrategy::Recovery,
        GrandStrategy::Expansion,
        GrandStrategy::Religion,
    ] {
        let plan = StrategicPlan {
            strategy,
            ..war_plan()
        };
        let home = ai.plan_at_home(&g, &plan);
        assert_eq!(home, None, "{}", strategy.as_str());
        ai.at_home(&home, &plan, |ai, given| {
            assert_eq!(*given, plan);
            assert_eq!(ai.victory_target, Some(VictoryTarget::Domination));
        });
    }
}

/// A whole turn: the campaigning seat holds the cards and the government its
/// Culture self would, not a conqueror's.
#[test]
fn a_campaigning_seat_governs_as_it_did_before() {
    let governed = |mut ai: AdvancedAi| {
        let mut g = board();
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|unit| g.units[unit].kind == "settler")
            .unwrap();
        g.found_city_for(0, g.units[&settler].pos, None);
        let civics = g.rules.civics.keys().cloned().collect::<Vec<_>>();
        g.players[0].civics.extend(civics);
        let plan = war_plan();
        let home = ai.plan_at_home(&g, &plan);
        ai.at_home(&home, &plan, |ai, plan| {
            ai.strategic_government(&mut g, 0, plan.strategy);
            ai.strategic_policies(&mut g, 0, ai.policy_lane(plan));
        });
        (g.players[0].government.clone(), g.players[0].policies.clone())
    };
    let culture = {
        let ai = AdvancedAi::targeting(VictoryTarget::Culture);
        ai.takes_a_spare_city.set(true);
        governed(ai)
    };
    assert_eq!(governed(away_from(VictoryTarget::Culture)), culture);
    let conqueror = AdvancedAi::targeting(VictoryTarget::Domination);
    assert_ne!(governed(conqueror), culture, "the two decks differ here");
}
