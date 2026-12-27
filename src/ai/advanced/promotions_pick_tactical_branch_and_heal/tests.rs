use super::*;
use crate::game::Game;

fn promo_board() -> (Game, u32) {
    let mut g = Game::new_full(2, 24, 16, 7303, 200, 0, false);
    let settler = g
        .units
        .values()
        .find(|u| u.owner == 0 && u.kind == "settler")
        .map(|u| u.pos)
        .expect("player 0 starts with settler");
    let cid = g.found_city_for(0, settler, None);
    let pos = g.cities[&cid].pos;
    let uid = g.spawn_unit("bombard", 0, pos);
    if let Some(u) = g.units.get_mut(&uid) {
        u.promotions.insert(crate::name!("grape_shot"));
        u.promotions.insert(crate::name!("crew_weapons"));
        u.promotions.insert(crate::name!("shrapnel"));
        u.promotions.insert(crate::name!("shells"));
        u.level = 5;
        u.xp = 400;
        u.hp = 45;
    }
    (g, uid)
}

#[test]
fn off_by_default_and_frozen_parity() {
    let (mut g, uid) = promo_board();
    let off = AdvancedAi::targeting(VictoryTarget::Domination);
    assert!(!off.promotions_pick_tactical_branch_and_heal);
    off.promote_military_units_tactically(&mut g, 0);
    assert_eq!(g.units[&uid].hp, 45);

    let mut frozen = AdvancedAi::targeting(VictoryTarget::Domination);
    frozen.enable_promotions_pick_tactical_branch_and_heal();
    frozen.rival_rules_frozen = true;
    frozen.promote_military_units_tactically(&mut g, 0);
    assert_eq!(g.units[&uid].hp, 45);
}

#[test]
fn picks_zero_effect_tier4_and_move_shoot_over_niche_numeric_bonus() {
    let (mut g, uid) = promo_board();
    assert!(
        AdvancedAi::tactical_promotion_score(&g, crate::name!("forward_observers"))
            > AdvancedAi::tactical_promotion_score(&g, crate::name!("advanced_rangefinding"))
    );
    assert!(
        AdvancedAi::tactical_promotion_score(&g, crate::name!("expert_crew"))
            > AdvancedAi::tactical_promotion_score(&g, crate::name!("advanced_rangefinding"))
    );
    assert!(
        AdvancedAi::tactical_promotion_score(&g, crate::name!("expert_marksman"))
            > AdvancedAi::tactical_promotion_score(&g, crate::name!("emplacement"))
    );

    let offered = g.available_promotions(uid);
    if !offered.is_empty() {
        let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
        ai.enable_promotions_pick_tactical_branch_and_heal();
        ai.promote_military_units_tactically(&mut g, 0);
        assert!(
            g.units[&uid].hp > 45,
            "wounded unit should receive +50 HP promotion heal"
        );
        assert!(
            g.units[&uid]
                .promotions
                .contains(&crate::name!("forward_observers"))
                || g.units[&uid]
                    .promotions
                    .contains(&crate::name!("expert_crew")),
            "expected forward_observers or expert_crew, got {:?}",
            g.units[&uid].promotions
        );
    }
}
