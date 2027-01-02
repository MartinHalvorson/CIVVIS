//! Compress multi-step visible walks, collapse redundant policy card edits,
//! cast missing regular World Congress ballots inside the frame, and schedule
//! urgent combat and key empire decisions ahead of routine orders when
//! `timed-turn-orders` is enabled.
use super::{Action, AdvancedAi, Game, Name, VictoryTarget};
use crate::game::DealItems;
use crate::Pos;
use std::collections::{BTreeMap, BTreeSet};

const MAX_JOINED_STEPS: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum PeacefulPriority {
    Found,
    Decision,
    Victory,
    Work,
    Project,
    Route,
    Routine,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum WarPriority {
    ImmediateDisposition,
    Bombardment,
    MeleeCapture,
    CriticalDecision,
    PolicyWindowForSpend,
    FrontlineSurvival,
    Remaining,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CreationSignature {
    City(Pos),
    Unit(Pos, Name),
    Spy,
    Other,
}

fn policy_edit(action: &Action) -> Option<(Name, bool)> {
    match action {
        Action::SlotPolicy { policy } => Some((*policy, true)),
        Action::UnslotPolicy { policy } => Some((*policy, false)),
        _ => None,
    }
}

/// Collapse each contiguous run of `SlotPolicy` / `UnslotPolicy` edits into its
/// minimal net `[UnslotPolicy..., SlotPolicy...]` diff while keeping separate
/// runs on opposite sides of purchases, upgrades, or government changes intact.
pub(crate) fn reduce_policy_edits(orders: &mut Vec<Action>) {
    let mut start = 0;
    while start < orders.len() {
        let end = start
            + orders[start..]
                .iter()
                .take_while(|a| policy_edit(a).is_some())
                .count();
        if end <= start + 1 {
            start += 1;
            continue;
        }
        let mut edits = BTreeMap::<Name, (bool, bool)>::new();
        for action in &orders[start..end] {
            let (name, put) = policy_edit(action).expect("checked policy edit");
            edits.entry(name).or_insert((!put, put)).1 = put;
        }
        let mut minimal = Vec::new();
        for desired in [false, true] {
            for action in &orders[start..end] {
                let (name, put) = policy_edit(action).expect("checked policy edit");
                if desired == put
                    && edits
                        .get(&name)
                        .is_some_and(|&(had, now)| had != now && desired == now)
                {
                    minimal.push(action.clone());
                    edits.remove(&name);
                }
            }
        }
        if minimal.len() < end - start {
            let count = minimal.len();
            orders.splice(start..end, minimal);
            start += count;
        } else {
            start = end;
        }
    }
}

/// Join `2..=12` consecutive single-tile `Action::Move` steps of the same
/// unlinked owned unit across visible, empty, non-city tiles into one
/// single-turn `Action::MoveTo` verified by `route_preview` and speculative
/// execution.
pub(crate) fn join_visible_moves(
    g: &Game,
    pid: usize,
    orders: &[Action],
) -> Option<(Action, usize)> {
    let Action::Move { unit, .. } = *orders.first()? else {
        return None;
    };
    let moving = g.units.get(&unit)?;
    if moving.owner != pid || moving.linked_to.is_some() {
        return None;
    }
    let mut steps = Vec::new();
    for action in orders.iter().take(MAX_JOINED_STEPS) {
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
        let mut trial = g.speculative_clone();
        if trial.apply(pid, &order).is_ok()
            && trial.next_id == g.next_id
            && trial.units.get(&unit).is_some_and(|u| u.pos == to)
        {
            return Some((order, end));
        }
    }
    None
}

fn is_combat_or_war_order(action: &Action) -> bool {
    matches!(
        action,
        Action::DeclareWar { .. }
            | Action::DeclareWarWithCasusBelli { .. }
            | Action::Attack { .. }
            | Action::Ranged { .. }
            | Action::CityStrike { .. }
            | Action::DistrictStrike { .. }
            | Action::EncampmentStrike { .. }
            | Action::AirStrike { .. }
            | Action::AirPillage { .. }
            | Action::PriorityTarget { .. }
            | Action::WmdStrike { .. }
            | Action::MassDriverStrike { .. }
            | Action::CoastalRaid { .. }
            | Action::TheologicalAttack { .. }
            | Action::CondemnHeretic { .. }
            | Action::KeepCity { .. }
            | Action::LiberateCity { .. }
            | Action::RazeCity { .. }
            | Action::RestoreCity { .. }
            | Action::RefuseCity { .. }
    )
}

pub(crate) fn is_war_turn(g: &Game, pid: usize, orders: &[Action]) -> bool {
    g.at_war_with_a_major(pid) || orders.iter().any(is_combat_or_war_order)
}

fn single_unit_actor(action: &Action) -> Option<u32> {
    match action {
        Action::Move { unit, .. }
        | Action::MoveTo { unit, .. }
        | Action::Attack { unit, .. }
        | Action::Ranged { unit, .. }
        | Action::FoundCity { unit }
        | Action::Improve { unit, .. }
        | Action::ImproveBeside { unit, .. }
        | Action::ContributeProject { unit, .. }
        | Action::ContributeDistrict { unit, .. }
        | Action::PerformConcert { unit }
        | Action::RetireGreatPerson { unit }
        | Action::UpgradeUnit { unit }
        | Action::Upgrade { unit, .. }
        | Action::DisbandUnit { unit }
        | Action::Pillage { unit }
        | Action::RepairImprovement { unit }
        | Action::ClearContamination { unit }
        | Action::CoastalRaid { unit, .. }
        | Action::AirRebase { unit, .. }
        | Action::Paradrop { unit, .. }
        | Action::Jump { unit, .. }
        | Action::AirStrike { unit, .. }
        | Action::AirPillage { unit, .. }
        | Action::PriorityTarget { unit, .. }
        | Action::AirPatrol { unit, .. }
        | Action::Fortify { unit }
        | Action::Promote { unit, .. }
        | Action::PlunderTradeRoute { unit }
        | Action::TransferTrader { unit, .. }
        | Action::Spread { unit }
        | Action::TheologicalAttack { unit, .. }
        | Action::CondemnHeretic { unit, .. }
        | Action::HealReligious { unit }
        | Action::RemoveHeresy { unit }
        | Action::LaunchInquisition { unit }
        | Action::EvangelizeBelief { unit, .. }
        | Action::ConvertBarbarians { unit }
        | Action::BuildRailroad { unit }
        | Action::BuildRoad { unit }
        | Action::PillageRoad { unit }
        | Action::RepairRoad { unit }
        | Action::RemoveImprovement { unit } => Some(*unit),
        _ => None,
    }
}

fn collect_excluded_and_moving_units<'a>(
    orders: impl Iterator<Item = &'a Action>,
) -> (BTreeSet<u32>, BTreeSet<u32>) {
    let mut excluded = BTreeSet::new();
    let mut moving = BTreeSet::new();
    for action in orders {
        match *action {
            Action::Swap { unit, other }
            | Action::LinkUnits { unit, with: other }
            | Action::CombineUnits { unit, with: other } => {
                excluded.extend([unit, other]);
                moving.extend([unit, other]);
            }
            Action::UnlinkUnits { unit } => {
                excluded.insert(unit);
                moving.insert(unit);
            }
            Action::Move { unit, .. }
            | Action::MoveTo { unit, .. }
            | Action::TransferTrader { unit, .. } => {
                moving.insert(unit);
            }
            _ => {}
        }
    }
    (excluded, moving)
}

fn unlinked_owned_unit(g: &Game, pid: usize, unit: u32, excluded: &BTreeSet<u32>) -> bool {
    !excluded.contains(&unit)
        && g.units
            .get(&unit)
            .is_some_and(|u| u.owner == pid && u.linked_to.is_none())
}

fn empty_owned_city_can_produce(g: &Game, pid: usize, city: u32, item: &crate::game::Item) -> bool {
    g.cities
        .get(&city)
        .is_some_and(|c| c.owner == pid && c.queue.is_empty() && g.can_produce(pid, city, item))
}

fn schedule_peaceful<T>(
    g: &Game,
    pid: usize,
    items: &mut [T],
    target: Option<VictoryTarget>,
    action_of: impl Fn(&T) -> &Action,
) {
    use PeacefulPriority::*;
    let (excluded, moving) = collect_excluded_and_moving_units(items.iter().map(&action_of));
    let mut jobs = BTreeMap::<u32, PeacefulPriority>::new();
    for item in items.iter() {
        let (unit, priority) = match *action_of(item) {
            Action::FoundCity { unit } => (unit, Found),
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
            _ => continue,
        };
        if unlinked_owned_unit(g, pid, unit, &excluded) {
            jobs.entry(unit)
                .and_modify(|cur| *cur = (*cur).min(priority))
                .or_insert(priority);
        }
    }

    items.sort_by_cached_key(|item| {
        let action = action_of(item);
        match action {
            Action::Research { .. } if g.players[pid].research.is_none() => Decision,
            Action::Civic { .. } if g.players[pid].civic.is_none() => Decision,
            Action::ChoosePantheon { .. }
            | Action::ChooseDedication { .. }
            | Action::ChooseSecretSociety { .. }
            | Action::Government { .. }
            | Action::CongressVote { .. } => Decision,
            Action::SpyMission { mission, .. } if mission == "disrupt_rocketry" => Victory,
            Action::Produce { city, item } if empty_owned_city_can_produce(g, pid, *city, item) => {
                Work
            }
            Action::TradeRoute { unit, city }
                if !moving.contains(unit)
                    && g.cities.contains_key(city)
                    && g.units.get(unit).is_some_and(|u| {
                        u.kind == "trader"
                            && u.owner == pid
                            && u.moves_left > 0.0
                            && g.city_at(u.pos)
                                .is_some_and(|home| g.cities[&home].owner == pid)
                    }) =>
            {
                Route
            }
            other => single_unit_actor(other)
                .and_then(|unit| jobs.get(&unit).copied())
                .unwrap_or(Routine),
        }
    });
}

fn schedule_war<T>(
    g: &Game,
    pid: usize,
    items: &mut [T],
    split_bombardment: bool,
    action_of: impl Fn(&T) -> &Action,
) {
    use WarPriority::*;
    let (excluded, _) = collect_excluded_and_moving_units(items.iter().map(&action_of));
    let combat_tier = |tier: WarPriority| {
        if split_bombardment {
            tier
        } else {
            Bombardment
        }
    };
    let has_policy_sensitive_spend = items.iter().any(|item| {
        matches!(
            action_of(item),
            Action::Government { .. }
                | Action::UpgradeUnit { .. }
                | Action::Upgrade { .. }
                | Action::Buy { .. }
                | Action::BuyBuilding { .. }
                | Action::BuyDistrict { .. }
        )
    });

    let mut jobs = BTreeMap::<u32, WarPriority>::new();
    for item in items.iter() {
        let (unit, priority) = match *action_of(item) {
            Action::Ranged { unit, .. }
            | Action::AirStrike { unit, .. }
            | Action::AirPillage { unit, .. }
            | Action::PriorityTarget { unit, .. } => (unit, combat_tier(Bombardment)),
            Action::Attack { unit, .. }
            | Action::TheologicalAttack { unit, .. }
            | Action::CoastalRaid { unit, .. }
            | Action::CondemnHeretic { unit, .. } => (unit, combat_tier(MeleeCapture)),
            Action::FoundCity { unit } => (unit, CriticalDecision),
            Action::UpgradeUnit { unit } | Action::Upgrade { unit, .. } => {
                (unit, FrontlineSurvival)
            }
            _ => continue,
        };
        if unlinked_owned_unit(g, pid, unit, &excluded) {
            jobs.entry(unit)
                .and_modify(|cur| *cur = (*cur).min(priority))
                .or_insert(priority);
        }
    }

    let pending_at_start = |city: u32| {
        g.cities
            .get(&city)
            .is_some_and(|c| c.owner == pid && c.captured_from.is_some())
    };

    items.sort_by_cached_key(|item| {
        let action = action_of(item);
        match action {
            Action::KeepCity { city }
            | Action::LiberateCity { city }
            | Action::RazeCity { city }
            | Action::RestoreCity { city }
            | Action::RefuseCity { city } => {
                if pending_at_start(*city) {
                    ImmediateDisposition
                } else {
                    combat_tier(MeleeCapture)
                }
            }
            Action::DeclareWar { .. }
            | Action::DeclareWarWithCasusBelli { .. }
            | Action::CityStrike { .. }
            | Action::DistrictStrike { .. }
            | Action::EncampmentStrike { .. }
            | Action::WmdStrike { .. }
            | Action::MassDriverStrike { .. } => combat_tier(Bombardment),
            Action::Research { .. } if g.players[pid].research.is_none() => CriticalDecision,
            Action::Civic { .. } if g.players[pid].civic.is_none() => CriticalDecision,
            Action::ChoosePantheon { .. }
            | Action::ChooseDedication { .. }
            | Action::ChooseSecretSociety { .. }
            | Action::CongressVote { .. } => CriticalDecision,
            Action::Government { .. } => {
                if has_policy_sensitive_spend {
                    PolicyWindowForSpend
                } else {
                    CriticalDecision
                }
            }
            Action::SlotPolicy { .. } | Action::UnslotPolicy { .. }
                if has_policy_sensitive_spend =>
            {
                PolicyWindowForSpend
            }
            Action::Buy { .. } | Action::BuyBuilding { .. } | Action::BuyDistrict { .. } => {
                FrontlineSurvival
            }
            Action::Produce { city, item } if empty_owned_city_can_produce(g, pid, *city, item) => {
                FrontlineSurvival
            }
            other => {
                if !split_bombardment {
                    if let Action::Swap { unit, other }
                    | Action::LinkUnits { unit, with: other }
                    | Action::CombineUnits { unit, with: other } = *other
                    {
                        if jobs.contains_key(&unit) || jobs.contains_key(&other) {
                            return Bombardment;
                        }
                    }
                }
                single_unit_actor(other)
                    .and_then(|unit| jobs.get(&unit).copied())
                    .unwrap_or(Remaining)
            }
        }
    });
}

/// Schedule `orders` in place for either a peaceful turn or a war/combat turn.
#[cfg(test)]
pub(crate) fn schedule_orders(
    g: &Game,
    pid: usize,
    orders: &mut [Action],
    target: Option<VictoryTarget>,
) {
    if is_war_turn(g, pid, orders) {
        schedule_war(g, pid, orders, true, |a| a);
    } else {
        schedule_peaceful(g, pid, orders, target, |a| a);
    }
}

fn visit_deal_city_ids_mut(deal: &mut DealItems, f: &mut impl FnMut(&mut u32) -> bool) -> bool {
    for cid in &mut deal.cities {
        if !f(cid) {
            return false;
        }
    }
    true
}

fn visit_action_entity_ids_mut(action: &mut Action, mut f: impl FnMut(&mut u32) -> bool) -> bool {
    match action {
        Action::Move { unit, .. }
        | Action::MoveTo { unit, .. }
        | Action::Attack { unit, .. }
        | Action::Ranged { unit, .. }
        | Action::FoundCity { unit }
        | Action::Improve { unit, .. }
        | Action::ImproveBeside { unit, .. }
        | Action::PerformConcert { unit }
        | Action::RetireGreatPerson { unit }
        | Action::UpgradeUnit { unit }
        | Action::DisbandUnit { unit }
        | Action::Pillage { unit }
        | Action::RepairImprovement { unit }
        | Action::ClearContamination { unit }
        | Action::CoastalRaid { unit, .. }
        | Action::AirRebase { unit, .. }
        | Action::Paradrop { unit, .. }
        | Action::Jump { unit, .. }
        | Action::AirStrike { unit, .. }
        | Action::AirPillage { unit, .. }
        | Action::PriorityTarget { unit, .. }
        | Action::AirPatrol { unit, .. }
        | Action::Fortify { unit }
        | Action::Promote { unit, .. }
        | Action::Upgrade { unit, .. }
        | Action::UnlinkUnits { unit }
        | Action::PlunderTradeRoute { unit }
        | Action::Spread { unit }
        | Action::TheologicalAttack { unit, .. }
        | Action::HealReligious { unit }
        | Action::RemoveHeresy { unit }
        | Action::LaunchInquisition { unit }
        | Action::EvangelizeBelief { unit, .. }
        | Action::ConvertBarbarians { unit }
        | Action::BuildRailroad { unit }
        | Action::BuildRoad { unit }
        | Action::PillageRoad { unit }
        | Action::RepairRoad { unit }
        | Action::RemoveImprovement { unit } => f(unit),
        Action::Swap { unit, other }
        | Action::CombineUnits { unit, with: other }
        | Action::LinkUnits { unit, with: other }
        | Action::CondemnHeretic {
            unit,
            target_unit: other,
        } => f(unit) && f(other),
        Action::MoveProduct { from, to, .. } => f(from) && f(to),
        Action::ContributeProject { unit, city }
        | Action::ContributeDistrict { unit, city }
        | Action::TradeRoute { unit, city }
        | Action::TransferTrader { unit, city } => f(unit) && f(city),
        Action::Produce { city, .. }
        | Action::Buy { city, .. }
        | Action::BuyBuilding { city, .. }
        | Action::BuyDistrict { city, .. }
        | Action::BuyPlot { city, .. }
        | Action::SwapTile { city, .. }
        | Action::AssignGovernor { city }
        | Action::AppointGovernor { city, .. }
        | Action::ReassignGovernor { city, .. }
        | Action::CityStrike { city, .. }
        | Action::WmdStrike { city, .. }
        | Action::EncampmentStrike { city, .. }
        | Action::DistrictStrike { city, .. }
        | Action::KeepCity { city }
        | Action::RazeCity { city }
        | Action::LiberateCity { city }
        | Action::RestoreCity { city }
        | Action::RefuseCity { city } => f(city),
        Action::FoundReligion { city, .. } => city.as_mut().is_none_or(&mut f),
        Action::AssignSpy { spy, city } => f(spy) && f(city),
        Action::SpyMission { spy, .. }
        | Action::PromoteSpy { spy, .. }
        | Action::SpyEscape { spy, .. } => f(spy),
        Action::AcceptDeal { deal } | Action::RejectDeal { deal } => f(deal),
        Action::CallSpecialSession { request } => f(request),
        Action::PeaceTerms { offer, request, .. } | Action::Trade { offer, request, .. } => {
            visit_deal_city_ids_mut(offer, &mut f) && visit_deal_city_ids_mut(request, &mut f)
        }
        Action::FoundCorporation { .. }
        | Action::Research { .. }
        | Action::Civic { .. }
        | Action::DeclareWar { .. }
        | Action::DeclareWarWithCasusBelli { .. }
        | Action::MakePeace { .. }
        | Action::Denounce { .. }
        | Action::SendDelegation { .. }
        | Action::SendEmbassy { .. }
        | Action::ProposeDefensivePact { .. }
        | Action::ProposeJointWar { .. }
        | Action::RequestPromise { .. }
        | Action::DemandGold { .. }
        | Action::ProposeDeal { .. }
        | Action::CongressVote { .. }
        | Action::ChooseDedication { .. }
        | Action::Government { .. }
        | Action::SlotPolicy { .. }
        | Action::UnslotPolicy { .. }
        | Action::SendEnvoy { .. }
        | Action::LevyMilitary { .. }
        | Action::RecruitGreatPerson { .. }
        | Action::PatronizeGreatPerson { .. }
        | Action::PassGreatPerson { .. }
        | Action::ChoosePantheon { .. }
        | Action::ChooseSecretSociety { .. }
        | Action::PromoteGovernor { .. }
        | Action::AimMassDriver { .. }
        | Action::MassDriverStrike { .. }
        | Action::EndTurn => true,
    }
}

fn action_references_id_from(action: &Action, start_next_id: u32) -> bool {
    let mut probe = action.clone();
    !visit_action_entity_ids_mut(&mut probe, |id| *id < start_next_id)
}

fn creation_signature(g: &Game, id: u32) -> CreationSignature {
    if let Some(city) = g.cities.get(&id) {
        CreationSignature::City(city.pos)
    } else if let Some(unit) = g.units.get(&id) {
        CreationSignature::Unit(unit.pos, unit.kind)
    } else if g.spies.contains_key(&id) {
        CreationSignature::Spy
    } else {
        CreationSignature::Other
    }
}

fn record_baseline_creations(
    before: &Game,
    pid: usize,
    orders: &[Action],
) -> Option<Vec<Vec<(u32, CreationSignature)>>> {
    let mut sim = before.clone();
    let mut by_order = Vec::with_capacity(orders.len());
    for action in orders {
        if sim.current != pid || sim.is_finished() {
            return None;
        }
        let prev = sim.next_id;
        if sim.apply(pid, action).is_err() {
            return None;
        }
        let mut created = Vec::new();
        for id in prev..sim.next_id {
            created.push((id, creation_signature(&sim, id)));
        }
        by_order.push(created);
    }
    Some(by_order)
}

fn remap_action(
    action: &Action,
    start_next_id: u32,
    id_map: &BTreeMap<u32, u32>,
) -> Option<Action> {
    let mut mapped = action.clone();
    let ok = visit_action_entity_ids_mut(&mut mapped, |id| {
        if *id < start_next_id {
            return true;
        }
        if let Some(&new_id) = id_map.get(id) {
            *id = new_id;
            true
        } else {
            false
        }
    });
    ok.then_some(mapped)
}

fn bind_step_creations(
    sim: &Game,
    prev_next_id: u32,
    expected: &[(u32, CreationSignature)],
    id_map: &mut BTreeMap<u32, u32>,
) -> bool {
    let actual_len = (sim.next_id.saturating_sub(prev_next_id)) as usize;
    if actual_len != expected.len() {
        return false;
    }
    let mut used = vec![false; actual_len];
    let actual: Vec<(u32, CreationSignature)> = (prev_next_id..sim.next_id)
        .map(|id| (id, creation_signature(sim, id)))
        .collect();
    for &(old_id, sig) in expected {
        let Some(pos) = actual
            .iter()
            .enumerate()
            .position(|(idx, &(_, actual_sig))| !used[idx] && actual_sig == sig)
        else {
            return false;
        };
        used[pos] = true;
        id_map.insert(old_id, actual[pos].0);
    }
    true
}

fn total_owned_charges(g: &Game, pid: usize) -> i32 {
    g.units
        .values()
        .filter(|u| u.owner == pid)
        .map(|u| u.charges)
        .sum()
}

struct ExpectedPostState<'a> {
    policy_civic: Option<u32>,
    policies: &'a crate::name_set::NameSet,
    gold: f64,
    faith: f64,
    charges: i32,
    check_policy_discounts: bool,
}

fn replay_indexed_and_compress(
    before: &Game,
    pid: usize,
    items: &[(usize, Action)],
    start_next_id: u32,
    creations: Option<&[Vec<(u32, CreationSignature)>]>,
    expected: &ExpectedPostState<'_>,
) -> Option<Vec<(usize, Action)>> {
    let mut test = before.clone();
    let mut id_map = BTreeMap::<u32, u32>::new();
    let mut out = Vec::with_capacity(items.len());
    let mut index = 0;

    while index < items.len() {
        if test.current != pid || test.is_finished() {
            return None;
        }
        let first_mapped = if creations.is_some() {
            remap_action(&items[index].1, start_next_id, &id_map)?
        } else {
            items[index].1.clone()
        };

        if matches!(first_mapped, Action::Move { .. }) {
            let mut move_run = Vec::new();
            for (_, candidate) in items[index..].iter().take(MAX_JOINED_STEPS) {
                let mapped = if creations.is_some() {
                    let Some(m) = remap_action(candidate, start_next_id, &id_map) else {
                        break;
                    };
                    m
                } else {
                    candidate.clone()
                };
                if !matches!(mapped, Action::Move { .. }) {
                    break;
                }
                move_run.push(mapped);
            }
            if move_run.len() >= 2 {
                if let Some((joined, count)) = join_visible_moves(&test, pid, &move_run) {
                    let prev_next_id = test.next_id;
                    if test.apply(pid, &joined).is_err() || test.next_id != prev_next_id {
                        return None;
                    }
                    if let Some(table) = creations {
                        if items[index..index + count]
                            .iter()
                            .any(|(orig, _)| !table[*orig].is_empty())
                        {
                            return None;
                        }
                    }
                    out.push((pid, joined));
                    index += count;
                    continue;
                }
            }
        }

        let prev_next_id = test.next_id;
        if test.apply(pid, &first_mapped).is_err() {
            return None;
        }
        if let Some(table) = creations {
            if !bind_step_creations(&test, prev_next_id, &table[items[index].0], &mut id_map) {
                return None;
            }
        }
        out.push((pid, first_mapped));
        index += 1;
    }

    if test.players[pid].policy_clock.civic != expected.policy_civic
        || &test.players[pid].policies != expected.policies
    {
        return None;
    }
    if expected.check_policy_discounts
        && (test.players[pid].gold + 1e-2 < expected.gold
            || test.players[pid].faith + 1e-2 < expected.faith
            || total_owned_charges(&test, pid) < expected.charges)
    {
        return None;
    }
    Some(out)
}

impl AdvancedAi {
    pub(crate) fn timed_turn_orders_on(&self) -> bool {
        self.timed_turn_orders
    }

    /// Reduce policy card churn, schedule combat or key peaceful decisions
    /// first, compress visible multi-step walks into `Action::MoveTo`, and
    /// validate on a fresh clone of `before_ordinary`. Returns `None` if no
    /// valid sequence applies cleanly, leaving the caller's original slice
    /// untouched.
    pub(crate) fn prepare_timed_turn_orders(
        &self,
        before_ordinary: &Game,
        after_ordinary: &Game,
        pid: usize,
        raw_ordinary: &[&(usize, Action)],
        can_remap_creations: bool,
    ) -> Option<Vec<(usize, Action)>> {
        if !self.timed_turn_orders {
            return None;
        }
        let mut reduced: Vec<Action> = raw_ordinary
            .iter()
            .filter(|entry| entry.0 == pid && !matches!(entry.1, Action::EndTurn))
            .map(|entry| entry.1.clone())
            .collect();
        if reduced.is_empty() {
            return None;
        }
        reduce_policy_edits(&mut reduced);

        let start_next_id = before_ordinary.next_id;
        let has_allocations = after_ordinary.next_id > start_next_id;
        let references_created_id = has_allocations
            && reduced
                .iter()
                .any(|action| action_references_id_from(action, start_next_id));
        let has_policy_edit = raw_ordinary.iter().any(|&(_, action)| {
            matches!(
                action,
                Action::SlotPolicy { .. } | Action::UnslotPolicy { .. } | Action::Government { .. }
            )
        });
        let expected = ExpectedPostState {
            policy_civic: after_ordinary.players[pid].policy_clock.civic,
            policies: &after_ordinary.players[pid].policies,
            gold: after_ordinary.players[pid].gold,
            faith: after_ordinary.players[pid].faith,
            charges: total_owned_charges(after_ordinary, pid),
            check_policy_discounts: has_policy_edit,
        };

        let indexed: Vec<(usize, Action)> = reduced.iter().cloned().enumerate().collect();
        let can_reorder = !has_allocations || can_remap_creations;
        if can_reorder {
            let creations = if references_created_id {
                record_baseline_creations(before_ordinary, pid, &reduced)
            } else {
                None
            };
            if !references_created_id || creations.is_some() {
                if is_war_turn(before_ordinary, pid, &reduced) {
                    for split_bombardment in [true, false] {
                        let mut candidate = indexed.clone();
                        schedule_war(
                            before_ordinary,
                            pid,
                            &mut candidate,
                            split_bombardment,
                            |(_, a)| a,
                        );
                        if let Some(out) = replay_indexed_and_compress(
                            before_ordinary,
                            pid,
                            &candidate,
                            start_next_id,
                            creations.as_deref(),
                            &expected,
                        ) {
                            return Some(out);
                        }
                    }
                } else {
                    let mut candidate = indexed.clone();
                    schedule_peaceful(
                        before_ordinary,
                        pid,
                        &mut candidate,
                        self.active_victory_target(before_ordinary),
                        |(_, a)| a,
                    );
                    if let Some(out) = replay_indexed_and_compress(
                        before_ordinary,
                        pid,
                        &candidate,
                        start_next_id,
                        creations.as_deref(),
                        &expected,
                    ) {
                        return Some(out);
                    }
                }
            }
        }

        // Fallback: preserve original reduced action order while still
        // compressing visible multi-step walks.
        replay_indexed_and_compress(
            before_ordinary,
            pid,
            &indexed,
            start_next_id,
            None,
            &expected,
        )
    }
}

#[cfg(test)]
mod tests;
