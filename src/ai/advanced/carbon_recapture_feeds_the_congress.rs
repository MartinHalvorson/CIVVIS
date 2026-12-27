//! `carbon-recapture-feeds-the-congress`: claims repeatable `carbon_recapture`
//! projects (`+30` Diplomatic Favor and `-50` CO2 per completion) in up to two
//! fast, unthreatened Industrial Zone cities across every planning lane once
//! `global_warming_mitigation` is adopted and Diplomatic Victory is enabled.
//!
//! **Why.** Every `carbon_recapture` completion pays `+30` instant Diplomatic
//! Favor and erases `50` CO2 emissions (removing late-game carbon Favor
//! penalties of 220-350 Favor observed in filmed games). Under
//! `lane-delegates-production-2`, late-game cities routinely loop repeatable
//! Campus/Commercial Hub projects on idle queues instead of converting excess
//! Industrial Zone production into `+6` to `+10` Favor/turn for deciding World
//! Leader ballots.
//!
//! **What the gene does.** When enabled on a planning controller with
//! Diplomatic Victory enabled, outside `GrandStrategy::Recovery`, once
//! `global_warming_mitigation` is adopted and either our seat has `>= 12` DVP
//! or positive `co2_emissions`:
//! - Claims `carbon_recapture` in up to [`CARBON_RECAPTURE_MAX_CITIES`]
//!   unthreatened, unstruck Industrial Zone cities that can finish it within
//!   [`CARBON_RECAPTURE_MAX_TURNS`] turns (and before the turn limit), ONLY on
//!   idle queues or over routine repeatable yield projects (never displacing
//!   districts, buildings, wonders, units, repairs, defense, Spaceports, Space
//!   projects, nuclear projects, or World Congress competitions).
//!
//! Strictly off by default; legacy and frozen rival controllers are unchanged.

use super::*;

pub(super) const CARBON_RECAPTURE: &str = "carbon_recapture";

/// Minimum Diplomatic Victory Points at which a clean empire still converts
/// spare Industrial Zone project queues into +30 Favor bursts.
const CARBON_RECAPTURE_MIN_DVP: i64 = 12;

/// Maximum simultaneous cities dedicated to `carbon_recapture`.
const CARBON_RECAPTURE_MAX_CITIES: usize = 2;

/// Maximum turns a city may take to complete `carbon_recapture`.
const CARBON_RECAPTURE_MAX_TURNS: f64 = 8.0;

fn routine_repeatable_project(g: &Game, pid: usize, item: &Item) -> bool {
    let Item::Project { project } = item else {
        return false;
    };
    if *project == CARBON_RECAPTURE
        || *project == "repair_outer_defenses"
        || Game::is_space_project(project)
        || matches!(
            project.as_str(),
            "manhattan_project"
                | "operation_ivy"
                | "build_nuclear_device"
                | "build_thermonuclear_device"
        )
    {
        return false;
    }
    if *project == "holy_site_prayers" && g.players[pid].religion.is_none() {
        return false;
    }
    let Some(spec) = g.rules.projects.get(project) else {
        return false;
    };
    spec.repeatable && !spec.requires_host_competition()
}

impl AdvancedAi {
    /// Claim repeatable `carbon_recapture` in up to two fast Industrial Zone
    /// cities on idle or routine repeatable project queues. Exact no-op while
    /// the gene is off.
    pub(super) fn claim_carbon_recapture(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        if !self.carbon_recapture_feeds_the_congress
            || !self.plays_planning_rules()
            || !g.victory_conditions.diplomatic
            || plan.strategy == GrandStrategy::Recovery
        {
            return;
        }
        let player = &g.players[pid];
        if !player
            .civics
            .contains(&crate::name!("global_warming_mitigation"))
            || (player.dvp < CARBON_RECAPTURE_MIN_DVP && player.co2_emissions <= f64::EPSILON)
        {
            return;
        }
        let city_ids = g.player_city_ids(pid);
        let mut active = city_ids
            .iter()
            .filter(|cid| {
                g.cities[cid]
                    .queue
                    .first()
                    .is_some_and(|head| matches!(head, Item::Project { project } if *project == CARBON_RECAPTURE))
            })
            .count();
        if active >= CARBON_RECAPTURE_MAX_CITIES {
            return;
        }
        let remaining = g
            .turn_limit()
            .map_or(f64::INFINITY, |limit| limit.saturating_sub(g.turn) as f64);

        let candidates: Vec<(f64, f64, u32, Item)> = {
            let _memo = g.query_memo();
            let mut list = Vec::new();
            for cid in city_ids {
                let city = &g.cities[&cid];
                if plan.threatened_city == Some(cid)
                    || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
                {
                    continue;
                }
                if self.launch_pad_holds_city(g, pid, cid)
                    || self.every_pad_holds_city(g, pid, cid)
                    || self.pillaged_repair_item(g, pid, cid).is_some()
                    || self.paused_district_finish_item(g, pid, cid).is_some()
                {
                    continue;
                }
                if let Some(head) = city.queue.first() {
                    if !routine_repeatable_project(g, pid, head)
                        || self.diplo_competition_holds(g, pid, cid, plan, head)
                        || self.near_done_head_holds(g, pid, cid, plan, head)
                    {
                        continue;
                    }
                }
                let production = g.city_yields(cid).production.max(0.5);
                let Some(item) = g.producible_items(pid, cid).into_iter().find(|item| {
                    matches!(item, Item::Project { project } if *project == CARBON_RECAPTURE)
                }) else {
                    continue;
                };
                let turns = g.item_remaining_cost_for_city(pid, cid, &item) / production;
                if turns <= CARBON_RECAPTURE_MAX_TURNS && turns <= remaining {
                    list.push((turns, production, cid, item));
                }
            }
            list.sort_by_shared(|(a_t, a_p, a_c, _), (b_t, b_p, b_c, _)| {
                a_t.total_cmp(b_t)
                    .then_with(|| b_p.total_cmp(a_p))
                    .then_with(|| a_c.cmp(b_c))
            });
            list
        };

        for (turns, production, cid, item) in candidates {
            if active >= CARBON_RECAPTURE_MAX_CITIES {
                break;
            }
            let head = g.cities[&cid].queue.first().cloned();
            let name = g.cities[&cid].name.clone();
            if g.apply(
                pid,
                &Action::Produce {
                    city: cid,
                    item: item.clone(),
                },
            )
            .is_ok()
            {
                active += 1;
                think!(
                    self.journal(),
                    Cities,
                    Decision,
                    "{name} runs Carbon Recapture for +30 Diplomatic Favor";
                    "carbon-recapture-feeds-the-congress: {production:.0} Production, \
                     {turns:.1} turns, ahead of {}",
                    head.map_or_else(
                        || "an idle queue".to_string(),
                        |prev| Self::plain_item(&prev)
                    )
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
    use crate::ai::advanced::tests::wonder_plan;
    use crate::game::install_test_district;

    fn carbon_fixture() -> (Game, u32) {
        let mut g = Game::new_full(2, 40, 24, 936_741, 250, 0, false);
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        g.barb_camps.clear();
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.resource = None;
        }
        g.found_city_for(0, (8, 8), None);
        g.found_city_for(1, (30, 8), None);
        let cid = g.player_city_ids(0)[0];
        install_test_district(&mut g, cid, "industrial_zone");
        g.players[0]
            .civics
            .insert(crate::name!("global_warming_mitigation"));
        g.players[0].dvp = 14;
        g.edit_rules()
            .projects
            .get_mut(CARBON_RECAPTURE)
            .expect("carbon_recapture spec")
            .cost = 20.0;
        g.turn = 140;
        g.board_written();
        (g, cid)
    }

    #[test]
    fn carbon_recapture_feeds_the_congress_is_opt_in_in_both_controllers() {
        opt_in_off_in_both_controllers("carbon-recapture-feeds-the-congress", |ai| {
            ai.carbon_recapture_feeds_the_congress
        });
    }

    #[test]
    fn claims_carbon_recapture_on_idle_and_routine_projects_without_displacing_buildings() {
        let (g, cid) = carbon_fixture();
        let plan = wonder_plan(GrandStrategy::Science, g.turn);

        // Off: leaves queue idle.
        let off = AdvancedAi::targeting(VictoryTarget::Science);
        let mut off_g = g.clone();
        off.claim_carbon_recapture(&mut off_g, 0, &plan);
        assert!(off_g.cities[&cid].queue.is_empty());

        // Legacy: inert even if toggled.
        let mut legacy = AdvancedAi::legacy();
        legacy.enable_carbon_recapture_feeds_the_congress();
        let mut legacy_g = g.clone();
        legacy.claim_carbon_recapture(&mut legacy_g, 0, &plan);
        assert!(legacy_g.cities[&cid].queue.is_empty());

        // On: claims carbon_recapture on an idle queue.
        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_carbon_recapture_feeds_the_congress();
        let mut on_g = g.clone();
        on.claim_carbon_recapture(&mut on_g, 0, &plan);
        assert!(matches!(
            on_g.cities[&cid].queue.first(),
            Some(Item::Project { project }) if *project == CARBON_RECAPTURE
        ));

        // On: does NOT displace an ordinary building.
        let mut building_g = g.clone();
        building_g.cities.get_mut(&cid).unwrap().queue = vec![Item::Building {
            building: crate::name!("granary"),
        }];
        on.claim_carbon_recapture(&mut building_g, 0, &plan);
        assert!(matches!(
            building_g.cities[&cid].queue.first(),
            Some(Item::Building { building }) if *building == "granary"
        ));

        // On: disabled when Diplomatic Victory is off.
        let mut no_diplo = g.clone();
        no_diplo.victory_conditions.diplomatic = false;
        on.claim_carbon_recapture(&mut no_diplo, 0, &plan);
        assert!(no_diplo.cities[&cid].queue.is_empty());
    }
}
