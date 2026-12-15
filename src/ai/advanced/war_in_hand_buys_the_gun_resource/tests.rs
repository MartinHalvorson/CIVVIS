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
    ai.enable_gun_resource_buys_the_tile();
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

#[cfg(any())]
fn war_in_hand_buys_the_gun_resource_is_opt_in() {
    assert!(!AdvancedAi::targeting(VictoryTarget::Science).war_in_hand_buys_the_gun_resource);
}

/// Off, a Science seat at war asks for no Niter and wants no Niter tile; on,
/// it asks the Bombard's Niter and wants the deposit, and journals why.
#[cfg(any())]
fn a_science_seat_at_war_asks_for_the_bombards_niter() {
    let (g, ai, _) = science_war();
    assert!(ai.siege_gun_resource_wants(&g, 0).is_empty(), "off");
    assert!(ai.gun_tile_resources_wanted(&g, 0).is_empty(), "off");

    let (g, mut ai, _) = science_war();
    ai.enable_war_in_hand_buys_the_gun_resource();
    ai.base.journal = crate::reasoning::Journal::recording();
    let wants = ai.siege_gun_resource_wants(&g, 0);
    assert_eq!(wants.len(), 1, "{wants:?}");
    assert_eq!(wants[0].resource, "RESOURCE_NITER");
    assert_eq!(wants[0].unit, "bombard");
    assert_eq!(
        ai.gun_tile_resources_wanted(&g, 0),
        BTreeSet::from([crate::name!("niter")])
    );
    assert!(
        ai.journal()
            .since(0)
            .thoughts
            .iter()
            .any(|thought| thought.detail.contains("war-in-hand-buys-the-gun-resource")),
        "the fire is journalled"
    );
}

/// A planned target we are not yet at war with opens nothing off
/// Domination, and neither does a plan with no target city.
#[cfg(any())]
fn only_a_war_in_hand_opens_the_want() {
    let (mut g, mut ai, _) = science_war();
    ai.enable_war_in_hand_buys_the_gun_resource();
    g.at_war.clear();
    assert!(ai.siege_gun_resource_wants(&g, 0).is_empty(), "at peace");
    assert!(ai.gun_tile_resources_wanted(&g, 0).is_empty(), "at peace");

    let (g, mut ai, _) = science_war();
    ai.enable_war_in_hand_buys_the_gun_resource();
    ai.plan.as_mut().unwrap().target_city = None;
    assert!(ai.siege_gun_resource_wants(&g, 0).is_empty(), "no target");
    assert!(ai.gun_tile_resources_wanted(&g, 0).is_empty(), "no target");
}

/// Under Domination the gene changes nothing: the planned target asks before
/// the war, as shipped.
#[cfg(any())]
fn domination_keeps_the_shipped_gate() {
    let (mut g, mut ai, _) = science_war();
    ai.victory_target = Some(VictoryTarget::Domination);
    g.at_war.clear();
    let off = ai.siege_gun_resource_wants(&g, 0);
    ai.enable_war_in_hand_buys_the_gun_resource();
    assert_eq!(ai.siege_gun_resource_wants(&g, 0), off);
    assert_eq!(off.len(), 1, "a planned Domination target asks: {off:?}");
}
