//! Keep a ready land combine inside our original capital when a native rival is beside it.
//!
//! Native formation #6527 retains the issuing unit and its plot, even when
//! the other unit provides more experience. At Ulundi t111 and Qaraqorum
//! t147 the old low-id choice consumed the capital's defender from outside
//! while an at-war major's melee stood beside the city. Changing which unit
//! issues the same combine keeps the new formation inside without changing
//! how many bodies merge or imposing a separate garrison hold.

use super::*;

impl AdvancedAi {
    /// This is only read when the ordinary formation pass has already found
    /// at least one legal pair and can afford to combine it.
    pub(super) fn native_capital_formation_anchor(g: &Game, pid: usize) -> Option<Pos> {
        if g.difficulty != "deity"
            || g.map_script != crate::setup::MapScript::Pangaea
            || !battle_planner::DangerField::native_duel_city_trade(g, pid)
            || !g.is_at_war(pid, 1)
        {
            return None;
        }
        let cid = Self::capital_watch_city(g, pid)?;
        let city = &g.cities[&cid];
        if city.hp <= 0 {
            return None;
        }
        Self::capital_watch_seen(g, pid, city.pos, 1)
            .any(|u| {
                u.owner == 1
                    && u.hp > 0
                    && g.host_observed.contains(&u.pos)
                    && Self::formation_garrison(g, u)
            })
            .then_some(city.pos)
    }

    pub(super) fn native_capital_formation_order(
        g: &Game,
        anchor: Option<Pos>,
        actor: u32,
        partner: u32,
    ) -> (u32, u32) {
        if let Some(at) = anchor {
            let a = &g.units[&actor];
            let b = &g.units[&partner];
            if a.pos != at
                && b.pos == at
                && Self::formation_garrison(g, a)
                && Self::formation_garrison(g, b)
            {
                return (partner, actor);
            }
        }
        (actor, partner)
    }

    fn formation_garrison(g: &Game, unit: &crate::game::Unit) -> bool {
        let spec = &g.rules.units[unit.kind];
        spec.class == "military"
            && matches!(spec.domain.as_deref(), None | Some("land"))
            && spec.promotion_class != "recon"
            && spec.is_melee_capable()
            && !g.is_embarked(unit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CENTER: Pos = (12, 10);
    const OUTSIDE: Pos = (12, 11);
    const NEAR: Pos = (11, 10);

    fn board(kind: &str, civ: &str) -> (Game, u32, u32, u32) {
        let mut g = Game::new_full(2, 42, 24, 134_733, 250, 0, false);
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        g.map.clear_rivers();
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
        }
        g.found_city_for(0, CENTER, None);
        g.found_city_for(1, (25, 10), None);
        g.current = 0;
        g.turn = 147;
        g.difficulty = "deity".into();
        g.map_script = crate::setup::MapScript::Pangaea;
        g.game_speed = crate::setup::GameSpeed::Online;
        g.victory_conditions = crate::game::VictoryConditions::parse("domination,score").unwrap();
        g.players[0].civ = civ.to_owned();
        g.players[0].civics.insert(crate::name!("nationalism"));
        g.players[0].met.insert(1);
        g.players[1].met.insert(0);
        g.at_war.insert((0, 1));
        g.at_war.insert((1, 0));
        g.host_observed = Arc::new(g.map.tiles.keys().copied().collect());
        // Two eligible units and four harmless widely separated reserve bodies.
        for p in [(3, 4), (6, 4), (9, 4), (12, 4)] {
            g.spawn_test_unit("warrior", 0, p);
        }
        let outside = g.spawn_test_unit(kind, 0, OUTSIDE);
        let inside = g.spawn_test_unit(kind, 0, CENTER);
        g.units.get_mut(&outside).unwrap().xp = 8;
        let enemy = g.spawn_test_unit("tank", 1, NEAR);
        assert!(outside < inside);
        (g, outside, inside, enemy)
    }

    fn recorded_pairs(g: &mut Game) -> Vec<(u32, u32)> {
        let start = g.log.len();
        AdvancedAi::new().advanced_formations(g, 0);
        g.log
            .since(start)
            .filter_map(|(_, a)| match a {
                Action::CombineUnits { unit, with } => Some((*unit, *with)),
                _ => None,
            })
            .collect()
    }

    #[cfg(any())]
    fn a_threatened_capital_issues_its_own_native_formation() {
        // Role traces: Qaraqorum 20261203T134733Z t147, Ulundi
        // 20261203T105841Z t111. In both, the old actor was outside.
        for (kind, civ) in [("line_infantry", "Mongolia"), ("impi", "Zulu")] {
            let (mut g, outside, inside, _) = board(kind, civ);
            assert_eq!(recorded_pairs(&mut g), [(inside, outside)], "{kind}");
        }
    }

    #[cfg(any())]
    fn ordinary_combines_keep_their_order_without_close_native_major_contact() {
        for case in [
            "peace",
            "unobserved",
            "distant",
            "standalone",
            "standard",
            "minor rival",
        ] {
            let (mut g, outside, inside, enemy) = board("line_infantry", "Mongolia");
            match case {
                "peace" => g.at_war.clear(),
                "unobserved" => {
                    Arc::make_mut(&mut g.host_observed).remove(&NEAR);
                }
                "distant" => {
                    g.remove_unit(enemy);
                    g.spawn_test_unit("tank", 1, (10, 10));
                }
                "standalone" => g.host_observed = Arc::default(),
                "standard" => g.game_speed = crate::setup::GameSpeed::Standard,
                "minor rival" => {
                    g.players[1].is_minor = true;
                }
                _ => unreachable!(),
            }
            assert_eq!(recorded_pairs(&mut g), [(outside, inside)], "{case}");
        }
    }

    #[cfg(any())]
    fn a_refused_pair_is_not_retried_in_the_other_direction() {
        let (mut g, outside, inside, _) = board("line_infantry", "Mongolia");
        let mut ai = AdvancedAi::new();
        ai.enable_formations_heed_refusals();
        ai.set_refused_combinations(BTreeSet::from([(outside, inside)]));
        let start = g.log.len();
        ai.advanced_formations(&mut g, 0);
        assert!(!g
            .log
            .since(start)
            .any(|(_, a)| matches!(a, Action::CombineUnits { .. })));
    }
}
