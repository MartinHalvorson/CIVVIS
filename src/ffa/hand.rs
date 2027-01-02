//! A proposed deck has no effect until it is complete. Give every major
//! one opportunity to confirm its final cards on its own observation.
use super::Inputs;
use civvis::ai::Ai;
use civvis::game::{Action, Game};

pub struct Script {
    pub inner: Box<dyn Ai + Send>,
    pub inputs: Inputs,
}

impl Ai for Script {
    fn uses_player_observation(&self) -> bool {
        self.inner.uses_player_observation()
    }
    fn set_fog_honest(&mut self, on: bool) {
        self.inner.set_fog_honest(on);
    }
    fn kept_yields_mode(&self) -> civvis::ai::player::ViewYields {
        self.inner.kept_yields_mode()
    }
    fn attach_journal(&mut self, journal: civvis::reasoning::Journal) {
        self.inner.attach_journal(journal);
    }
    fn take_turn(&mut self, g: &mut Game, pid: usize) {
        let limit = self.inputs.at(g.turn).map_or(usize::MAX, |n| n.get());
        play(g, pid, limit, |copy| self.inner.take_turn(copy, pid));
    }
}

fn edit(a: &Action) -> bool {
    matches!(a, Action::SlotPolicy { .. } | Action::UnslotPolicy { .. })
}

fn capacity(g: &Game, pid: usize) -> usize {
    let slots = g.gov_slots(pid);
    (slots.economic + slots.diplomatic + slots.military + slots.wildcard).max(0) as usize
}

// Clear first so a card moving to a different row always has room.
// If we cannot submit the entire edit, leave the previous cards alone.
fn confirm(g: &mut Game, pid: usize, limit: usize, plan: &Game) {
    if g.in_anarchy(pid) || g.players[pid].government.is_none() {
        return;
    }
    // A paid unlock marks this turn as a civic turn. Do not turn
    // a free draft into an automatic Gold payment on replay.
    if g.policy_change_cost(pid) > 0. && plan.players[pid].policy_clock.civic != Some(g.turn) {
        return;
    }
    let before = &g.players[pid].policies;
    let after = &plan.players[pid].policies;
    let size = capacity(g, pid);
    let remaining = limit.saturating_sub(g.log.len());
    if remaining == 0
        || remaining < size.saturating_sub(before.len())
        || after.len() > size
        || (before.len() == size && (before == after || after.len() < size))
    {
        return;
    }
    let remove = before
        .iter()
        .filter(|p| !after.contains(*p))
        .map(|&policy| Action::UnslotPolicy { policy });
    let add = after
        .iter()
        .filter(|p| !before.contains(*p))
        .map(|&policy| Action::SlotPolicy { policy });
    let orders = remove.chain(add).collect::<Vec<_>>();
    let mut trial = g.clone();
    if orders.len() <= remaining {
        for action in orders {
            if trial.apply(pid, &action).is_err() {
                return;
            }
        }
    } else if before.len() >= size {
        return;
    }
    // Sometimes the planner omits the second card in Chiefdom. Sometimes
    // the turn has room to fill open slots but not to replace old cards.
    // Prefer the proposed cards, never adding a new Dark Age restriction.
    if trial.players[pid].policies.len() < size && trial.log.len() < limit {
        let preferred = [
            civvis::name!("urban_planning"),
            civvis::name!("survey"),
            civvis::name!("god_king"),
            civvis::name!("charismatic_leader"),
            civvis::name!("discipline"),
        ];
        let mut menu = trial.available_policies(pid);
        menu.sort_by_cached_key(|card| {
            (
                !after.contains(card),
                preferred
                    .iter()
                    .position(|p| p == card)
                    .unwrap_or(preferred.len()),
            )
        });
        for policy in menu {
            if trial.players[pid].policies.len() >= size || trial.log.len() >= limit {
                break;
            }
            if trial
                .rules
                .policies
                .get(policy)
                .is_some_and(|spec| !spec.dark_age)
            {
                let _ = trial.apply(pid, &Action::SlotPolicy { policy });
            }
        }
    }
    if trial.players[pid].policies.len() == size && trial.players[pid].policies != *before {
        *g = trial;
    }
}

// Keep the order of every non-card action. A later purchase or founding
// may no longer be legal once an intermediate card is removed. Do not
// reuse ids beyond a failed creation.
fn replay(
    g: &mut Game,
    pid: usize,
    orders: &[&Action],
    at: usize,
    limit: usize,
    plan: &Game,
) -> usize {
    for (i, &order) in orders.iter().enumerate() {
        if i == at {
            confirm(g, pid, limit, plan);
        }
        if !edit(order) && (g.is_finished() || g.current != pid || g.apply(pid, order).is_err()) {
            return i;
        }
    }
    if at == orders.len() {
        confirm(g, pid, limit, plan);
    }
    orders.len()
}

pub(super) fn play(g: &mut Game, pid: usize, limit: usize, planner: impl FnOnce(&mut Game)) {
    let mark = g.log.len();
    let mut plan = g.clone();
    planner(&mut plan);
    let orders = plan
        .log
        .since(mark)
        .take_while(|(owner, _)| *owner == pid)
        .map(|(_, order)| order)
        .collect::<Vec<_>>();
    // A new government's slot layout must be known before confirmation.
    let change = orders
        .iter()
        .rposition(|o| matches!(o, Action::Government { .. }));
    let holes = capacity(g, pid).saturating_sub(g.players[pid].policies.len());
    // An incomplete government can otherwise wait the entire game for
    // the first few errands to fit alongside its cards. Our stack and
    // defense orders already precede this pass. Leave war turns alone.
    let at = if change.is_none()
        && holes > 0
        && holes <= limit.saturating_sub(mark)
        && !g.at_war_with_a_major(pid)
        && !plan.at_war_with_a_major(pid)
    {
        0
    } else if let Some(first) = orders.iter().position(|o| edit(o)) {
        change.map_or(first, |i| first.max(i + 1))
    } else {
        *g = plan;
        return;
    };
    let mut proposed = g.clone();
    let done = replay(&mut proposed, pid, &orders, at, limit, &plan);
    // An invalid step beyond the cap cannot veto an earlier full turn.
    if done == orders.len() || proposed.log.len() >= limit {
        *g = proposed;
        return;
    }
    // If the new deck would cut off a later order, try keeping the old
    // one. Both trials use the original board and the same single plan.
    let kept = replay(g, pid, &orders, usize::MAX, limit, &plan);
    if kept < done {
        *g = proposed;
    }
    resume(g, pid, &orders, kept.max(done), limit, &plan);
}

// Both candidate hands stopped before filling the turn. Only skip
// expenses that cannot allocate a unit, city or offer id. Revalidate
// every later non-card order on this same private board. No new choice
// or receipt from the simultaneous host is available here.
fn resume(
    g: &mut Game,
    pid: usize,
    orders: &[&Action],
    mut failed: usize,
    limit: usize,
    plan: &Game,
) {
    while failed < orders.len() && g.log.len() < limit && !g.is_finished() && g.current == pid {
        match *orders[failed] {
            Action::UpgradeUnit { .. } => {}
            Action::SendEmbassy { player } if !g.is_human_seat(player) => {}
            _ => break,
        }
        failed += 1;
        failed += replay(g, pid, &orders[failed..], usize::MAX, limit, plan);
    }
}

#[cfg(test)]
mod tests;
