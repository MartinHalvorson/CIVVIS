use super::super::*;

/// Two seats at war; our Science campaign aims at their city, walled 300 at a
/// city strength of 50. We know Metal Casting, so the Bombard (55, 20 Niter)
/// is unlocked over the Trebuchet (45), and we hold and earn no Niter.
fn science_war() -> (Game, AdvancedAi, u32) {
    let mut g = Game::new_full(2, 40, 26, 79_301, 500, 0, false);
    g.current = 0;
    let settlers: Vec<_> = g
        .units
        .values()
        .filter(|u| u.kind == "settler")
        .map(|u| (u.owner, u.pos))
        .collect();
    for (owner, pos) in settlers {
        g.found_city_for(owner, pos, None);
    }
    let target = g.player_city_ids(1)[0];
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.players[0].techs.extend(
        [
            "archery",
            "masonry",
            "engineering",
            "mining",
            "bronze_working",
            "military_engineering",
            "metal_casting",
        ]
        .map(crate::name::Name::new),
    );
    for building in ["walls", "medieval_walls", "renaissance_walls"] {
        g.cities
            .get_mut(&target)
            .unwrap()
            .buildings
            .push(crate::name::Name::new(building));
    }
    g.cities.get_mut(&target).unwrap().wall_hp = 300;
    std::sync::Arc::make_mut(&mut g.observed_city_strength).insert(target, 50.0);
    g.turn = 150;
    g.at_war.insert((0, 1));
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_siege_buys_the_gun_resource();
    ai.plan = Some(StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(target),
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: g.turn,
        rush: false,
    });
    assert_eq!(g.strategic_resource_rate(0, "niter"), 0.0);
    (g, ai, target)
}

#[test]
fn war_in_hand_buys_the_gun_resource_is_opt_in() {
    assert!(!AdvancedAi::targeting(VictoryTarget::Science).war_in_hand_buys_the_gun_resource);
}

/// Under Domination the gene changes nothing: the planned target asks before
/// the war, as shipped.
#[test]
fn domination_keeps_the_shipped_gate() {
    let (mut g, mut ai, _) = science_war();
    ai.victory_target = Some(VictoryTarget::Domination);
    g.at_war.clear();
    let off = ai.siege_gun_resource_wants(&g, 0);
    ai.enable_war_in_hand_buys_the_gun_resource();
    assert_eq!(ai.siege_gun_resource_wants(&g, 0), off);
    assert_eq!(off.len(), 1, "a planned Domination target asks: {off:?}");
}
