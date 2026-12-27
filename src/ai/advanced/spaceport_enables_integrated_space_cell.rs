//! `spaceport-enables-integrated-space-cell`: build `military_academy` or
//! `seaport` (or its immediate tier-2 prerequisite) in a Spaceport city so
//! `integrated_space_cell` actually grants its `+15%` Space Race Production
//! multiplier across every launch and Laser Station.
//!
//! **Why.** `policies/deck.rs` places `integrated_space_cell` at the very
//! top of the Science policy deck, yet Civ VI Gathering Storm
//! (`src/game/build_speed.rs:508-512`) only applies its `+15%` bonus in a
//! city that has a `military_academy` or `seaport`. Spaceport cities with an
//! existing Encampment or Harbor often skip that final building and leave
//! `+15%` Space Race speed unused across all five launches and Laser projects.
//!
//! **What the gene does.** On any non-Recovery planning seat approaching or
//! in the Space Race (`world_era >= 5` or `space_race` civic unlocked), if a
//! safe Spaceport city (completed or in-progress Spaceport) has neither
//! `military_academy` nor `seaport` and its queue is not running a Space
//! project, Spaceport, Wonder, or held build, claims `military_academy` or
//! `seaport` (or `armory`/`shipyard` once its tier-3 tech is unlocked) when
//! buildable within `10` turns (`8` turns for a prerequisite).
//!
//! Strictly off by default; `AdvancedAi::legacy()` and frozen rival chairs
//! remain bit-identical.

use super::*;
use crate::ai::advanced::hint_runs_the_claims::HINT_ATTACK_MEMORY;

const ISC_ENABLER_MAX_TURNS: f64 = 10.0;
const ISC_PREREQ_MAX_TURNS: f64 = 8.0;

impl AdvancedAi {
    /// Claim `military_academy` or `seaport` (or its immediate tier-2
    /// prerequisite) in Spaceport cities lacking both. Exact no-op while off.
    pub(super) fn claim_spaceport_integrated_cell_enabler(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !self.spaceport_enables_integrated_space_cell
            || !self.plays_planning_rules()
            || plan.strategy == GrandStrategy::Recovery
        {
            return;
        }
        let player = &g.players[pid];
        let has_space_race_civic = player.civics.contains(&crate::name!("space_race"));
        if !has_space_race_civic && g.world_era < 5 {
            return;
        }
        let has_mil_sci = player.techs.contains(&crate::name!("military_science"));
        let has_elec = player.techs.contains(&crate::name!("electricity"));

        let cids = g.player_city_ids(pid);
        for cid in cids {
            let city = &g.cities[&cid];
            let has_spaceport = g.city_has_district_family(city, crate::name!("spaceport"))
                || matches!(
                    city.queue.first(),
                    Some(Item::District { district, .. }) if *district == "spaceport"
                );
            if !has_spaceport {
                continue;
            }
            let already_enabled = city
                .buildings
                .iter()
                .any(|b| *b == "military_academy" || *b == "seaport");
            if already_enabled {
                continue;
            }
            if city.last_attacked > 0
                && g.turn.saturating_sub(city.last_attacked) <= HINT_ATTACK_MEMORY
            {
                continue;
            }
            if let Some(head) = city.queue.first() {
                if matches!(head, Item::Project { project } if Game::is_space_project(project))
                    || matches!(head, Item::District { district, .. } if *district == "spaceport")
                    || matches!(head, Item::Wonder { .. })
                    || matches!(head, Item::Building { building } if matches!(
                        building.as_str(),
                        "military_academy" | "seaport" | "armory" | "shipyard"
                    ))
                    || self.diplo_wonder_holds(g, pid, cid, plan, head)
                    || self.diplo_competition_holds(g, pid, cid, plan, head)
                    || self.near_done_head_holds(g, pid, cid, plan, head)
                    || self.capital_door_defender_holds(g, pid, cid, head)
                    || self.post_peace_defender_holds(g, pid, head)
                    || Self::queued_wall_breaker(g, head)
                {
                    continue;
                }
            }

            let production = g.city_yields(cid).production.max(0.5);
            let producible = g.producible_items(pid, cid);
            let mut chosen: Option<(u8, f64, Item)> = None;
            for item in producible {
                let Item::Building { building } = &item else {
                    continue;
                };
                let (rank, cap) = match building.as_str() {
                    "military_academy" => (0u8, ISC_ENABLER_MAX_TURNS),
                    "seaport" => (1u8, ISC_ENABLER_MAX_TURNS),
                    "armory" if has_mil_sci => (2u8, ISC_PREREQ_MAX_TURNS),
                    "shipyard" if has_elec => (3u8, ISC_PREREQ_MAX_TURNS),
                    _ => continue,
                };
                let turns = g.item_remaining_cost_for_city(pid, cid, &item) / production;
                if turns > cap {
                    continue;
                }
                let better = chosen.as_ref().is_none_or(|(old_r, old_t, _)| {
                    rank.cmp(old_r).then_with(|| turns.total_cmp(old_t)).is_lt()
                });
                if better {
                    chosen = Some((rank, turns, item));
                }
            }

            if let Some((_, turns, item)) = chosen {
                let cname = g.cities[&cid].name.clone();
                if g.apply(
                    pid,
                    &Action::Produce {
                        city: cid,
                        item: item.clone(),
                    },
                )
                .is_ok()
                {
                    think!(
                        self.journal(),
                        Cities,
                        Decision,
                        "{cname} builds {} to unlock Integrated Space Cell (+15% Space Race Prod)",
                        Self::plain_item(&item);
                        "spaceport-enables-integrated-space-cell: {production:.0} Prod, {turns:.1} turns"
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spaceport_encampment_fixture() -> (Game, u32) {
        let mut g = Game::new_with(crate::game::GameOptions::new(2, 24, 16, 214_001, 200, 0));
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
        let cap = g.player_city_ids(0)[0];
        crate::game::install_test_district(&mut g, cap, "spaceport");
        crate::game::install_test_district(&mut g, cap, "encampment");
        g.cities
            .get_mut(&cap)
            .unwrap()
            .buildings
            .push(crate::name!("armory"));
        g.players[0].techs.insert(crate::name!("military_science"));
        g.players[0].civics.insert(crate::name!("space_race"));
        g.world_era = 6;
        g.edit_rules()
            .buildings
            .get_mut("military_academy")
            .expect("military_academy in rules")
            .cost = 15.0;
        g.board_written();
        (g, cap)
    }

    fn plan(strategy: GrandStrategy, turn: u32) -> StrategicPlan {
        StrategicPlan {
            strategy,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: turn,
        }
    }

    #[test]
    fn spaceport_isc_enabler_is_opt_in_and_off_in_legacy_and_frozen() {
        assert!(!AdvancedAi::new().spaceport_enables_integrated_space_cell);
        assert!(!AdvancedAi::legacy().spaceport_enables_integrated_space_cell);

        let (mut g, cap) = spaceport_encampment_fixture();
        let p = plan(GrandStrategy::Science, g.turn);
        let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
        frozen.enable_spaceport_enables_integrated_space_cell();
        frozen.set_rival_rules_frozen();
        frozen.claim_spaceport_integrated_cell_enabler(&mut g, 0, &p);
        assert!(g.cities[&cap].queue.is_empty());
    }

    #[test]
    fn claims_military_academy_in_spaceport_city_and_never_interrupts_space_project() {
        let (mut g, cap) = spaceport_encampment_fixture();
        let p = plan(GrandStrategy::Science, g.turn);

        // Off stays inert.
        let mut off = AdvancedAi::targeting(VictoryTarget::Science);
        let mut g_off = g.clone();
        off.claim_spaceport_integrated_cell_enabler(&mut g_off, 0, &p);
        assert!(g_off.cities[&cap].queue.is_empty());

        // Active Space project is never interrupted.
        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_spaceport_enables_integrated_space_cell();
        let mut g_space = g.clone();
        g_space
            .cities
            .get_mut(&cap)
            .unwrap()
            .queue
            .push(Item::Project {
                project: crate::name!("exoplanet_expedition"),
            });
        on.claim_spaceport_integrated_cell_enabler(&mut g_space, 0, &p);
        assert!(matches!(
            g_space.cities[&cap].queue.first(),
            Some(Item::Project { project }) if *project == "exoplanet_expedition"
        ));

        // Idle Spaceport city claims Military Academy.
        on.claim_spaceport_integrated_cell_enabler(&mut g, 0, &p);
        assert!(
            matches!(
                g.cities[&cap].queue.first(),
                Some(Item::Building { building }) if *building == "military_academy"
            ),
            "expected military_academy queued, got {:?}",
            g.cities[&cap].queue
        );
    }
}
