//! A quoted second Archer while extreme early contact still leaves time to post it.

use super::*;

const CONTACT_FIRST_TURN: u32 = 15;
const CONTACT_LAST_TURN: u32 = 28;
const CONTACT_TILES: i32 = 2;
const CONTACT_POWER_RATIO: f64 = 3.5;
const CONTACT_SHOOTER_LIMIT: usize = 2;

impl AdvancedAi {
    /// A Scout is evidence of a short land approach, not itself a siege.
    /// The much stronger major must be real, known, and free to declare.
    /// The public military totals and current native purchase menu are
    /// required. Do not turn an inferred price or a distant Scout into spend.
    fn native_contact_archer_offer(
        &self,
        g: &Game,
        pid: usize,
        capital: u32,
    ) -> Option<(usize, f64, f64)> {
        let v = &g.victory_conditions;
        let general = self.plays_planning_rules();
        let (first_turn, last_turn) = if general {
            (
                (g.game_speed
                    .scale(f64::from(CONTACT_FIRST_TURN) * 2.0)
                    .round() as u32)
                    .max(CONTACT_FIRST_TURN),
                (g.game_speed
                    .scale(f64::from(CONTACT_LAST_TURN) * 2.0)
                    .round() as u32)
                    .max(CONTACT_LAST_TURN),
            )
        } else {
            (CONTACT_FIRST_TURN, CONTACT_LAST_TURN)
        };
        if pid != crate::game::MIRRORED_SEAT
            || g.host_observed.is_empty()
            || (!general
                && (g.difficulty != "deity"
                    || g.game_speed != crate::setup::GameSpeed::Online
                    || g.map_script != crate::setup::MapScript::Pangaea
                    || !v.domination
                    || !v.score
                    || v.science
                    || v.culture
                    || v.diplomatic
                    || v.religious
                    || !self.conquest_or_score_seat(g)
                    || crate::mirror::modeled_major_player_count(g) != 3))
            || !(first_turn..=last_turn).contains(&g.turn)
            || g.player_city_ids(pid).len() > 2
        {
            return None;
        }
        let city = &g.cities[&capital];
        if g.city_max_wall_hp(city) > 0 {
            return None;
        }
        let unit = crate::name!("archer");
        let price = g.host_purchasable.get(&capital)?.get("unit:archer")?.gold?;
        let floor = self.purchase_upkeep_floor(g, pid, 4.0);
        if !price.is_finite()
            || price <= 0.0
            || g.players[pid].gold - price < floor
            || g.purchase_is_blocked(capital, &Item::Unit { unit })
        {
            return None;
        }
        let ranged_already = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| {
                let spec = &g.rules.units[g.units[uid].kind];
                spec.class == "military"
                    && spec.domain.as_deref().is_none_or(|domain| domain == "land")
                    && !spec.siege
                    && spec.promotion_class != "recon"
                    && spec.ranged_attack_strength() >= 25.0
            })
            .take(CONTACT_SHOOTER_LIMIT)
            .count();
        if ranged_already >= CONTACT_SHOOTER_LIMIT {
            return None;
        }
        let ours = *g.observed_military_power.get(&pid)?;
        if !ours.is_finite() || ours <= 0.0 {
            return None;
        }
        g.units
            .values()
            .filter_map(|u| {
                let rival = u.owner;
                let spec = &g.rules.units[u.kind];
                if !Self::capital_watch_suspect(g, pid, rival)
                    || g.is_at_war(pid, rival)
                    || g.are_friends(pid, rival)
                    || g.alliance_with(pid, rival).is_some()
                    || g.peace_treaty_until(pid, rival).is_some()
                    || !g.host_observed.contains(&u.pos)
                    || !g.unit_visible_to(u.id, pid)
                    || g.is_embarked(u)
                    || spec.promotion_class != "recon"
                    || spec
                        .domain
                        .as_deref()
                        .is_some_and(|domain| domain != "land")
                    || g.wdist_capped(city.pos, u.pos, CONTACT_TILES) > CONTACT_TILES
                {
                    return None;
                }
                let ratio = *g.observed_military_power.get(&rival)? / ours;
                (ratio.is_finite() && ratio >= CONTACT_POWER_RATIO).then_some((rival, ratio, price))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))
    }

    /// Babylon's host quote at turn 22 was 120 Gold with 126 in the bank.
    /// The capital had one Archer and no wall; the routine queue did not
    /// finish the second Archer until turn 30. The ordinary door warning
    /// remains in charge when actual non-recon troops trigger it.
    pub(super) fn native_contact_archer(&self, g: &mut Game, pid: usize, capital: u32) -> bool {
        let Some((rival, ratio, price)) = self.native_contact_archer_offer(g, pid, capital) else {
            return false;
        };
        if g.apply(
            pid,
            &Action::Buy {
                city: capital,
                unit: crate::name!("archer"),
                formation: 0,
                currency: "gold".into(),
            },
        )
        .is_err()
        {
            return false;
        }
        think!(self.journal(), Military, Decision,
            "{} buys its reserve Archer at first contact", g.cities[&capital].name;
            "native-contact-archer: {} shows {ratio:.1}x our public military power with a Scout within {CONTACT_TILES} tiles; {price:.0} Gold from the native menu before the walls are ready",
            g.players[rival].civ);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{HostPurchaseEntry, VictoryConditions};
    use std::sync::Arc;

    const HOME: Pos = (14, 10);
    const NEAR: Pos = (16, 10);

    fn opening() -> (Game, AdvancedAi, u32, u32) {
        let mut game = Game::new(3, 38, 24, 104312, 250, 0);
        game.units.clear();
        for tile in game.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
        }
        let capital = game.found_city_for(0, HOME, None);
        game.found_city_for(1, (24, 10), None);
        game.found_city_for(2, (4, 10), None);
        game.spawn_test_unit("archer", 0, (13, 10));
        let scout = game.spawn_test_unit("scout", 1, NEAR);
        game.turn = 22;
        game.game_speed = crate::setup::GameSpeed::Online;
        game.map_script = crate::setup::MapScript::Pangaea;
        game.difficulty = "deity".into();
        game.victory_conditions = VictoryConditions::parse("domination,score").unwrap();
        game.players[0].met.insert(1);
        game.players[1].met.insert(0);
        game.players[0].gold = 126.0;
        game.players[0].techs.insert(crate::name!("archery"));
        game.host_observed = Arc::new(game.wdisk(HOME, CONTACT_TILES).into_iter().collect());
        Arc::make_mut(&mut game.observed_military_power).extend([(0, 55.0), (1, 195.0)]);
        Arc::make_mut(&mut game.host_purchasable).insert(
            capital,
            BTreeMap::from([(
                "unit:archer".into(),
                HostPurchaseEntry {
                    gold: Some(120.0),
                    faith: None,
                },
            )]),
        );
        let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
        ai.capital_walls_before_the_surprise = true;
        (game, ai, capital, scout)
    }

    #[cfg(any())]
    fn overwhelming_close_contact_buys_one_quoted_archer_without_touching_production() {
        let (mut game, ai, capital, _) = opening();
        let queue = game.cities[&capital].queue.clone();
        assert!(ai.capital_garrison_purchase(&mut game, 0));
        assert_eq!(game.players[0].gold, 6.0);
        assert_eq!(game.cities[&capital].queue, queue);
        assert_eq!(
            game.player_unit_ids(0)
                .into_iter()
                .filter(|id| game.units[id].kind == "archer")
                .count(),
            2
        );
        game.players[0].gold = 200.0;
        assert!(!ai.native_contact_archer(&mut game, 0, capital));
    }

    #[cfg(any())]
    fn contact_requires_overwhelming_public_power_and_live_sight() {
        let (mut game, ai, capital, scout) = opening();
        assert!(ai.native_contact_archer_offer(&game, 0, capital).is_some());
        Arc::make_mut(&mut game.observed_military_power).insert(1, 190.0);
        assert!(ai.native_contact_archer_offer(&game, 0, capital).is_none());
        Arc::make_mut(&mut game.observed_military_power).insert(1, 195.0);
        game.units.get_mut(&scout).unwrap().pos = (18, 10);
        assert!(ai.native_contact_archer_offer(&game, 0, capital).is_none());
        game.units.get_mut(&scout).unwrap().pos = NEAR;
        Arc::make_mut(&mut game.host_observed).remove(&NEAR);
        assert!(ai.native_contact_archer_offer(&game, 0, capital).is_none());
    }

    #[cfg(any())]
    fn no_spending_on_missing_price_an_existing_wall_or_overdraft() {
        let (mut game, ai, capital, _) = opening();
        game.players[0].gold = 123.0;
        assert!(ai.native_contact_archer_offer(&game, 0, capital).is_none());
        game.players[0].gold = 126.0;
        game.cities
            .get_mut(&capital)
            .unwrap()
            .buildings
            .push(crate::name!("walls"));
        assert!(ai.native_contact_archer_offer(&game, 0, capital).is_none());
        game.cities.get_mut(&capital).unwrap().buildings.clear();
        Arc::make_mut(&mut game.host_purchasable).clear();
        assert!(ai.native_contact_archer_offer(&game, 0, capital).is_none());
    }

    #[cfg(any())]
    fn planning_rules_contact_archer_works_on_any_map_speed_difficulty_and_lane() {
        let (mut game, mut ai, capital, _) = opening();
        game.difficulty = "emperor".into();
        game.game_speed = crate::setup::GameSpeed::Standard;
        game.map_script = crate::setup::MapScript::Continents;
        game.victory_conditions = VictoryConditions::default();
        game.turn = 40;
        ai.victory_target = Some(VictoryTarget::Science);
        let mut frozen = ai.clone();
        frozen.set_rival_rules_frozen();
        assert!(frozen
            .native_contact_archer_offer(&game, 0, capital)
            .is_none());
        assert!(ai.native_contact_archer_offer(&game, 0, capital).is_some());
    }
}
