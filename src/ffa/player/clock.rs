//! Once the urgent and treaty decisions are in, make a full plan on this
//! player's copy. If it overflows the order budget, try the same walk as
//! one normal move-to order. Never join turns, cross an undiscovered tile
//! or request an endpoint that a single action cannot reach this turn.
use super::{Action, AdvancedAi, Ai, Game};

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

// Pull only choices that our current cities and research panel can
// already make. Keep combat turns in their original order. Check that all
// later choices still play through. If one fails, keep the original plan.
fn bring_forward(g: &Game, pid: usize, orders: &mut [Action], left: usize) {
    if left < 2 || g.at_war_with_a_major(pid) {
        return;
    }
    let mut insert = 0;
    for i in 0..orders.len() {
        let safe = match &orders[i] {
            Action::Research { .. } => g.players[pid].research.is_none(),
            Action::Civic { .. } => g.players[pid].civic.is_none(),
            Action::Produce { city, item } => g.cities.get(city).is_some_and(|c| {
                c.owner == pid && c.queue.is_empty() && g.can_produce(pid, *city, item)
            }),
            _ => false,
        };
        if safe {
            orders[insert..=i].rotate_right(1);
            insert += 1;
            if insert >= left {
                break;
            }
        }
    }
}

// Put a Settler who can found this turn ahead of routine movements.
// A Builder already at the job site only needs one command. Keep each
// path in order and replay the full plan to check earlier prerequisites.
fn civilians(g: &Game, pid: usize, orders: &mut [Action]) {
    if g.at_war_with_a_major(pid)
        || orders.iter().any(|a| {
            matches!(
                a,
                Action::DeclareWar { .. } | Action::DeclareWarWithCasusBelli { .. }
            )
        })
    {
        return;
    }
    let task = |a: &Action| match a {
        Action::FoundCity { unit } => Some((*unit, 0)),
        Action::Improve { unit, .. } | Action::RepairImprovement { unit } => Some((*unit, 2)),
        _ => None,
    };
    let finish: std::collections::BTreeMap<_, _> = orders
        .iter()
        .filter_map(task)
        .filter(|(id, _)| {
            g.units
                .get(id)
                .is_some_and(|u| u.owner == pid && u.linked_to.is_none())
        })
        .collect();
    orders.sort_by_cached_key(|a| match a {
        Action::Research { .. } if g.players[pid].research.is_none() => 1,
        Action::Civic { .. } if g.players[pid].civic.is_none() => 1,
        Action::Move { unit, .. }
        | Action::MoveTo { unit, .. }
        | Action::FoundCity { unit }
        | Action::RepairImprovement { unit }
        | Action::Improve { unit, .. } => finish.get(unit).copied().unwrap_or(3),
        _ => 3,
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
    bring_forward(g, pid, &mut rest, limit - mark);
    civilians(g, pid, &mut rest);
    if !replay(g, pid, &rest, limit) {
        *g = original;
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::situation;
    use super::*;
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
        bring_forward(&g, 0, &mut orders, 2);
        assert_eq!(orders[0], next);
        orders.rotate_left(1);
        g.players[0].research = Some("mining".into());
        bring_forward(&g, 0, &mut orders, 2);
        assert_eq!(orders[2], next);
    }

    #[test]
    fn a_switch_does_not_jump_ahead_of_an_existing_plan_in_either_pass() {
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
        for left in [1, 2] {
            let mut work = plan.clone();
            bring_forward(&g, 0, &mut work, left);
            civilians(&g, 0, &mut work);
            assert_eq!(work, plan);
        }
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
        civilians(&g, 0, &mut actions);
        assert_eq!(actions, [approach, plant, improve, first, last]);
    }
}
