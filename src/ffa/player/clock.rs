//! Once the urgent and treaty decisions are in, make a full plan on this
//! player's copy. If it overflows the order budget, try the same walk as
//! one normal move-to order. Never join turns, cross an undiscovered tile
//! or request an endpoint that a single action cannot reach this turn.
use super::{Action, AdvancedAi, Ai, Game};
use civvis::ai::VictoryTarget;

fn join(g: &Game, pid: usize, orders: &[Action]) -> Option<(Action, usize)> {
    let Action::Move { unit, .. } = *orders.first()? else {
        return None;
    };
    let moving = g.units.get(&unit)?;
    if moving.owner != pid || moving.linked_to.is_some() {
        return None;
    }
    let mut steps = Vec::new();
    for action in orders.iter().take(12) {
        let Action::Move { unit: id, to } = *action else {
            break;
        };
        if id != unit
            || !g.player_can_see(pid, to)
            || !g.units_at(to).is_empty()
            || g.city_at(to).is_some()
        {
            break;
        }
        steps.push((to, 0));
    }
    for end in (2..=steps.len()).rev() {
        let to = steps[end - 1].0;
        if g.route_preview(unit, to).as_deref() != Some(&steps[..end]) {
            continue;
        }
        let order = Action::MoveTo { unit, to };
        let mut test = g.speculative_clone();
        if test.apply(pid, &order).is_ok() && test.units.get(&unit).is_some_and(|u| u.pos == to) {
            return Some((order, end));
        }
    }
    None
}

// On a peaceful turn, bring forward work we can complete. Keep the steps
// leading to each job together, in the original order. Replaying the whole
// turn below checks prerequisites, including other units vacating a tile.
fn schedule(g: &Game, pid: usize, orders: &mut [Action], target: Option<VictoryTarget>) {
    use std::collections::{BTreeMap, BTreeSet};

    if g.at_war_with_a_major(pid)
        || orders.iter().any(|a| {
            matches!(
                a,
                Action::DeclareWar { .. }
                    | Action::DeclareWarWithCasusBelli { .. }
                    | Action::Attack { .. }
                    | Action::Ranged { .. }
                    | Action::CityStrike { .. }
                    | Action::DistrictStrike { .. }
                    | Action::EncampmentStrike { .. }
                    | Action::AirStrike { .. }
            )
        })
    {
        return;
    }

    #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    enum Priority {
        Found,
        Decision,
        Victory,
        Work,
        Project,
        Route,
        Routine,
    }
    use Priority::*;

    let mut jobs = BTreeMap::new();
    let mut moving = BTreeSet::new();
    for order in orders.iter() {
        let (unit, priority) = match *order {
            Action::FoundCity { unit } => (unit, Found),
            // A charged unit at its destination can still miss every
            // chance to act behind several dozen unrelated walks.
            Action::Spread { unit }
                if target == Some(VictoryTarget::Religion)
                    && g.players[pid].religion.is_some()
                    && g.units
                        .get(&unit)
                        .is_some_and(|u| u.religion == g.players[pid].religion) =>
            {
                (unit, Victory)
            }
            Action::PerformConcert { unit } if target == Some(VictoryTarget::Culture) => {
                (unit, Victory)
            }
            Action::Improve { unit, .. }
            | Action::ImproveBeside { unit, .. }
            | Action::RepairImprovement { unit } => (unit, Work),
            Action::RetireGreatPerson { unit }
            | Action::ContributeProject { unit, .. }
            | Action::ContributeDistrict { unit, .. } => (unit, Project),
            Action::Swap { unit, other } | Action::LinkUnits { unit, with: other } => {
                moving.extend([unit, other]);
                continue;
            }
            Action::Move { unit, .. }
            | Action::MoveTo { unit, .. }
            | Action::TransferTrader { unit, .. }
            | Action::UnlinkUnits { unit, .. } => {
                moving.insert(unit);
                continue;
            }
            _ => continue,
        };
        if g.units
            .get(&unit)
            .is_some_and(|u| u.owner == pid && u.linked_to.is_none())
        {
            jobs.entry(unit).or_insert(priority);
        }
    }
    // Some keys involve production legality, so compute each key once.
    orders.sort_by_cached_key(|a| match a {
        Action::Research { .. } if g.players[pid].research.is_none() => Decision,
        Action::Civic { .. } if g.players[pid].civic.is_none() => Decision,
        Action::ChooseDedication { .. } | Action::CongressVote { .. } => Decision,
        Action::Produce { city, item }
            if g.cities.get(city).is_some_and(|c| {
                c.owner == pid && c.queue.is_empty() && g.can_produce(pid, *city, item)
            }) =>
        {
            Work
        }
        // Starting a route from an earlier location can be legal but
        // serve an entirely different city. Keep transfers in place.
        Action::TradeRoute { unit, city }
            if !moving.contains(unit)
                && g.cities.contains_key(city)
                && g.units.get(unit).is_some_and(|u| {
                    u.kind == "trader"
                        && u.owner == pid
                        && u.moves_left > 0.
                        && g.city_at(u.pos)
                            .is_some_and(|home| g.cities[&home].owner == pid)
                }) =>
        {
            Route
        }
        Action::Move { unit, .. }
        | Action::MoveTo { unit, .. }
        | Action::Spread { unit }
        | Action::PerformConcert { unit }
        | Action::FoundCity { unit }
        | Action::Fortify { unit }
        | Action::Improve { unit, .. }
        | Action::ImproveBeside { unit, .. }
        | Action::RepairImprovement { unit }
        | Action::RetireGreatPerson { unit }
        | Action::ContributeProject { unit, .. }
        | Action::ContributeDistrict { unit, .. } => jobs.get(unit).copied().unwrap_or(Routine),
        _ => Routine,
    });
}

fn replay(g: &mut Game, pid: usize, orders: &[Action], limit: usize) -> bool {
    let mut index = 0;
    while index < orders.len() {
        if g.current != pid || g.is_finished() {
            return false;
        }
        if g.log.len() < limit {
            if let Some((order, n)) = join(g, pid, &orders[index..]) {
                if g.apply(pid, &order).is_err() {
                    return false;
                }
                index += n;
                continue;
            }
        }
        if g.apply(pid, &orders[index]).is_err() {
            return false;
        }
        index += 1;
    }
    true
}

pub(super) fn fit(g: &mut Game, pid: usize, ai: &mut AdvancedAi, limit: usize) {
    let mark = g.log.len();
    if limit <= mark || limit == usize::MAX {
        ai.take_turn(g, pid);
        return;
    }
    let mut original = g.clone();
    ai.take_turn(&mut original, pid);
    if original.log.len() <= limit + 1 {
        *g = original;
        return;
    }
    let mut rest = original
        .log
        .since(mark)
        .take_while(|(seat, _)| *seat == pid)
        .map(|(_, a)| a.clone())
        .collect::<Vec<_>>();
    super::cards::reduce(&mut rest);
    schedule(g, pid, &mut rest, ai.victory_target());
    // A civic noticed a turn late may have opened the planner's copy
    // for free. Fitting the same edits on this board must not pay Gold
    // and thereby invent a new civic turn for the final confirmation.
    if !replay(g, pid, &rest, limit)
        || g.players[pid].policy_clock.civic != original.players[pid].policy_clock.civic
    {
        *g = original;
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::situation;
    use super::*;

    #[test]
    fn budget_includes_the_walk_and_the_spread_of_our_own_religion() {
        let mut g = situation();
        let scout = g.spawn_unit("scout", 0, (3, 10));
        let unit = g.spawn_unit("missionary", 0, (12, 11));
        g.players[0].religion = Some("buddhism".into());
        g.units.get_mut(&unit).unwrap().religion = Some("buddhism".into());
        let routine = Action::Move {
            unit: scout,
            to: (4, 10),
        };
        let approach = Action::Move { unit, to: (13, 11) };
        let spread = Action::Spread { unit };
        let original = [routine.clone(), approach.clone(), spread.clone()];
        let mut v = g.player_decision_view(0);
        let mut plan = original.clone();
        schedule(&v, 0, &mut plan, Some(VictoryTarget::Science));
        assert_eq!(plan, original);
        schedule(&v, 0, &mut plan, Some(VictoryTarget::Religion));
        assert_eq!(plan, [approach, spread.clone(), routine]);
        let start = v.log.len();
        assert!(replay(&mut v, 0, &plan, start + 2));
        assert_eq!(v.log.since(start).nth(1).unwrap().1, spread);

        let mut plan = original.clone();
        g.units.get_mut(&unit).unwrap().religion = Some("islam".into());
        schedule(&g, 0, &mut plan, Some(VictoryTarget::Religion));
        assert_eq!(plan, original);
    }

    #[test]
    fn a_ready_concert_can_use_the_last_input_but_never_overrides_a_battle() {
        let mut g = situation();
        let city = g.city_at((14, 11)).unwrap();
        let pos = (14, 12);
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        tile.owner_city = Some(city);
        tile.district = Some(civvis::name!("campus"));
        let campus = g.cities.get_mut(&city).unwrap();
        campus.districts.insert(civvis::name!("campus"), pos);
        campus.buildings.push(civvis::name!("university"));
        let unit = g.spawn_unit("rock_band", 0, pos);
        g.units
            .get_mut(&unit)
            .unwrap()
            .promotions
            .insert(civvis::name!("reggae_rock"));
        let scout = g.spawn_unit("scout", 0, (3, 10));
        let routine = Action::Move {
            unit: scout,
            to: (4, 10),
        };
        let show = Action::PerformConcert { unit };
        let original = [routine.clone(), show.clone()];
        let mut plan = original.clone();
        let mut v = g.player_decision_view(0);
        schedule(&v, 0, &mut plan, Some(VictoryTarget::Religion));
        assert_eq!(plan, original);
        schedule(&v, 0, &mut plan, Some(VictoryTarget::Culture));
        assert_eq!(plan, [show.clone(), routine]);
        let start = v.log.len();
        assert!(replay(&mut v, 0, &plan, start + 1));
        assert_eq!(v.log.since(start).next().unwrap().1, show);

        g.at_war.insert((0, 1));
        let mut plan = original.clone();
        schedule(&g, 0, &mut plan, Some(VictoryTarget::Culture));
        assert_eq!(plan, original);
    }

    #[test]
    fn shortening_a_turn_cannot_invent_a_paid_policy_window() {
        use civvis::{game::PlanningRole, name, setup::GameSpeed, strategies};
        let mut g = situation();
        g.game_speed = GameSpeed::Online;
        g.set_planning_role(PlanningRole::Seat);
        g.turn = 63;
        let p = &mut g.players[0];
        p.civics.extend([
            name!("code_of_laws"),
            name!("craftsmanship"),
            name!("early_empire"),
            name!("state_workforce"),
            name!("feudalism"),
        ]);
        p.government = Some("chiefdom".into());
        p.policies.extend([name!("survey"), name!("god_king")]);
        p.policy_clock.civic = Some(62);
        p.policy_clock.opened = Some(62);
        p.policy_clock.changed = Some(62);
        p.gold = 500.;
        let start = g.player_decision_view(0);
        assert!(start.policy_change_cost(0) > 0.);

        let draft = |v: &mut Game, limit| {
            let (mut ai, _) = strategies::planner_named("moonshot").unwrap();
            ai.set_fog_honest(true);
            fit(v, 0, &mut ai, limit);
        };
        let mut raw = start.clone();
        draft(&mut raw, usize::MAX);
        assert_eq!(raw.players[0].policy_clock.civic, Some(62));
        for cap in 1..raw.log.len() {
            let mut v = start.clone();
            crate::ffa::hand::play(&mut v, 0, cap, |copy| draft(copy, cap));
            assert_eq!(v.players[0].policy_clock.civic, Some(62), "cap {cap}");
        }
    }

    #[test]
    fn one_completed_route_has_the_same_end_as_both_steps() {
        let mut g = situation();
        let id = g.spawn_unit("warrior", 0, (2, 10));
        let mut v = g.player_decision_view(0);
        let path = [
            Action::Move {
                unit: id,
                to: (3, 10),
            },
            Action::Move {
                unit: id,
                to: (4, 10),
            },
        ];
        let (order, len) = join(&v, 0, &path).expect("two steps in view");
        assert_eq!(len, 2);
        let mut straight = v.clone();
        for a in &path {
            straight.apply(0, a).unwrap();
        }
        v.apply(0, &order).unwrap();
        assert_eq!(v.units[&id].pos, straight.units[&id].pos);
        assert_eq!(v.units[&id].moves_left, straight.units[&id].moves_left);
        assert_eq!(v.log.len() + 1, straight.log.len());
    }
    #[test]
    fn change_of_heading_or_unit_or_a_second_day_requires_another_input() {
        let mut g = situation();
        let id = g.spawn_unit("warrior", 0, (2, 10));
        let other = g.spawn_unit("warrior", 0, (4, 11));
        let v = g.player_decision_view(0);
        let step = Action::Move {
            unit: id,
            to: (3, 10),
        };
        let go_back = Action::Move {
            unit: id,
            to: (2, 10),
        };
        let next = Action::Move {
            unit: other,
            to: (4, 10),
        };
        assert!(join(&v, 0, &[step.clone(), go_back]).is_none());
        assert!(join(&v, 0, &[step.clone(), next]).is_none());
        let steps = [
            step,
            Action::Move {
                unit: id,
                to: (4, 10),
            },
            Action::Move {
                unit: id,
                to: (5, 10),
            },
        ];
        assert_eq!(join(&v, 0, &steps).unwrap().1, 2);
    }
    #[test]
    fn queue_needs_a_real_city_but_urgent_research_can_use_a_free_slot() {
        let mut g = situation();
        let id = g.spawn_unit("warrior", 0, (2, 10));
        let next = Action::Research {
            tech: civvis::name!("pottery"),
        };
        let mut orders = [
            Action::Move {
                unit: id,
                to: (3, 10),
            },
            Action::Move {
                unit: id,
                to: (4, 10),
            },
            next.clone(),
        ];
        schedule(&g, 0, &mut orders, None);
        assert_eq!(orders[0], next);
        orders.rotate_left(1);
        g.players[0].research = Some("mining".into());
        schedule(&g, 0, &mut orders, None);
        assert_eq!(orders[2], next);
    }

    #[test]
    fn a_switch_does_not_jump_ahead_of_an_existing_plan() {
        let mut g = situation();
        let a = g.spawn_unit("warrior", 0, (2, 10));
        let b = g.spawn_unit("warrior", 0, (4, 11));
        g.players[0].research = Some("mining".into());
        g.players[0].civic = Some("foreign_trade".into());
        let plan = [
            Action::Move {
                unit: a,
                to: (3, 10),
            },
            Action::Move {
                unit: b,
                to: (4, 10),
            },
            Action::Research {
                tech: civvis::name!("pottery"),
            },
            Action::Civic {
                civic: civvis::name!("craftsmanship"),
            },
        ];
        assert!(join(&g, 0, &plan).is_none());
        let mut work = plan.clone();
        schedule(&g, 0, &mut work, None);
        assert_eq!(work, plan);
    }

    #[test]
    fn a_ready_route_can_use_the_last_slot_but_a_transfer_must_keep_its_origin() {
        let mut g = situation();
        let unit = g.spawn_unit("trader", 0, (2, 10));
        let city = g.city_at((7, 13)).unwrap();
        let to = g.city_at((2, 16)).unwrap();
        let walk = Action::Move {
            unit: g.spawn_unit("warrior", 0, (3, 11)),
            to: (4, 11),
        };
        let route = Action::TradeRoute { unit, city };
        let mut ready = [walk.clone(), route.clone()];
        schedule(&g, 0, &mut ready, None);
        assert_eq!(ready, [route.clone(), walk.clone()]);
        for before in [
            Action::TransferTrader { unit, city: to },
            Action::MoveTo { unit, to: (2, 16) },
            Action::Swap {
                unit: g.spawn_unit("warrior", 0, (2, 11)),
                other: unit,
            },
        ] {
            let plan = [walk.clone(), before, route.clone()];
            let mut kept = plan.clone();
            schedule(&g, 0, &mut kept, None);
            assert_eq!(kept, plan);
        }
        g.units.get_mut(&unit).unwrap().moves_left = 0.;
        let mut idle = [walk.clone(), route.clone()];
        schedule(&g, 0, &mut idle, None);
        assert_eq!(idle, [walk, route]);
    }

    #[test]
    fn a_free_queue_is_valuable_but_a_switch_or_future_city_cannot_skip_the_walk() {
        let mut g = situation();
        let city = g.city_at((2, 10)).unwrap();
        let walk = Action::Move {
            unit: g.spawn_unit("warrior", 0, (3, 11)),
            to: (4, 11),
        };
        let item = civvis::game::Item::Unit {
            unit: civvis::name!("scout"),
        };
        let produce = Action::Produce {
            city,
            item: item.clone(),
        };
        let future = Action::Produce {
            city: u32::MAX,
            item: item.clone(),
        };
        let mut work = [walk.clone(), future.clone(), produce.clone()];
        schedule(&g, 0, &mut work, None);
        assert_eq!(work, [produce.clone(), walk.clone(), future.clone()]);
        g.cities.get_mut(&city).unwrap().queue.push(item);
        let mut work = [walk.clone(), future.clone(), produce.clone()];
        schedule(&g, 0, &mut work, None);
        assert_eq!(work, [walk, future, produce]);
    }

    #[test]
    fn the_last_input_for_a_project_keeps_the_persons_approach_and_defers_to_combat() {
        let mut g = situation();
        let unit = g.spawn_unit("great_general", 0, (2, 10));
        let walk = Action::Move {
            unit: g.spawn_unit("warrior", 0, (3, 11)),
            to: (4, 11),
        };
        let destination = Action::MoveTo { unit, to: (2, 16) };
        let use_person = Action::RetireGreatPerson { unit };
        let plan = [walk.clone(), destination.clone(), use_person.clone()];
        let mut safe = plan.clone();
        schedule(&g, 0, &mut safe, None);
        assert_eq!(safe, [destination, use_person, walk]);
        for attack in [
            Action::DeclareWar { player: 1 },
            Action::Ranged {
                unit: 7,
                target: (8, 12),
            },
        ] {
            let mut fight = plan.to_vec();
            fight.push(attack);
            let original = fight.clone();
            schedule(&g, 0, &mut fight, None);
            assert_eq!(fight, original);
        }
        g.at_war.insert((0, 1));
        let mut busy = plan.clone();
        schedule(&g, 0, &mut busy, None);
        assert_eq!(busy, plan);
    }

    #[test]
    fn city_founding_keeps_the_settlers_walk_and_leaves_the_other_moves_alone() {
        let mut g = situation();
        let unit = g.spawn_unit("settler", 0, (12, 6));
        let worker = g.spawn_unit("builder", 0, (3, 10));
        let warrior = g.spawn_unit("warrior", 0, (2, 10));
        let first = Action::Move {
            unit: warrior,
            to: (2, 11),
        };
        let last = Action::Move {
            unit: warrior,
            to: (2, 12),
        };
        let approach = Action::Move { unit, to: (13, 6) };
        let plant = Action::FoundCity { unit };
        let improve = Action::Improve {
            unit: worker,
            improvement: civvis::name!("farm"),
        };
        let mut actions = vec![
            first.clone(),
            last.clone(),
            improve.clone(),
            approach.clone(),
            plant.clone(),
        ];
        schedule(&g, 0, &mut actions, None);
        assert_eq!(actions, [approach, plant, improve, first, last]);
    }
}
