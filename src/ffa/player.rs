//! Two opt-in players for local matches. Both get the same public view
//! and order limit as their opponents. Only the postgame observer can
//! match a proposed action to its outcome.
use super::review::Notes;
use super::Inputs;
use civvis::ai::{ffa_tactics, AdvancedAi, Ai};
use civvis::game::{Action, Game};
use civvis::strategies;

mod ages;
mod cards;
mod clock;
mod commerce;
mod finish;
mod growth;
mod intercept;
mod opening;
mod races;
mod sites;
mod table;

pub(super) fn names() -> &'static [&'static str] {
    &["ffa", "ffa-raid"]
}

pub(super) fn build(
    name: &str,
    notes: Option<Notes>,
    inputs: Inputs,
) -> Result<Box<dyn Ai + Send>, String> {
    let (strategy, raid) = match name {
        "ffa" => (
            concat!(
                "moonshot+builder-charge-window+first-luxury-first-2+trade-growth-to-district",
                "+denial-nearest-finish+faith-war-at-match-point-2+religious-match-point-defence"
            ),
            false,
        ),
        "ffa-raid" => ("siege", true),
        _ => return Err(format!("unknown FFA player {name:?}")),
    };
    let (mut ai, _) = strategies::planner_named(strategy)?;
    ai.set_fog_honest(true);
    Ok(Box::new(Player {
        ai,
        raid,
        notes,
        inputs,
        finish: Default::default(),
        trends: Default::default(),
        borders: Default::default(),
    }))
}

struct Player {
    ai: AdvancedAi,
    raid: bool,
    inputs: Inputs,
    notes: Option<Notes>,
    finish: finish::Choice,
    trends: races::Trends,
    borders: table::Borders,
}

struct Order {
    action: Action,
    reason: &'static str,
}

impl Order {
    fn new(action: Action, reason: &'static str) -> Self {
        Self { action, reason }
    }

    // A second observation can lose a restriction on a proposal,
    // and a tactical action can change what is available. Read the
    // acting copy's current choices. Never query the host for a retry.
    fn terms_available(&self, g: &Game, pid: usize) -> bool {
        use civvis::game::ActionFamilies;
        !matches!(
            self.action,
            Action::ProposeDeal { .. } | Action::AcceptDeal { .. }
        ) || g
            .legal_actions_within(pid, ActionFamilies::DIPLOMACY | ActionFamilies::DEALS)
            .contains(&self.action)
    }

    fn spends(&self) -> bool {
        matches!(
            self.action,
            Action::BuyPlot { .. }
                | Action::BuyBuilding { .. }
                | Action::Buy { .. }
                | Action::PatronizeGreatPerson { .. }
        )
    }
}

impl Player {
    fn limit(&self, turn: u32) -> usize {
        self.inputs
            .at(turn)
            .map_or(usize::MAX, std::num::NonZeroUsize::get)
    }

    fn available(&self, g: &Game) -> usize {
        self.limit(g.turn).saturating_sub(g.log.len())
    }

    fn note_moves(&self, g: &Game, start: usize, reason: &'static str) {
        if let Some(notes) = &self.notes {
            for (i, (_, action)) in g.log.since(start).enumerate() {
                notes.record(g.turn, start + i, reason, action.clone(), Ok(()));
            }
        }
    }

    fn plan(&mut self, v: &Game, pid: usize, budget: usize) -> (table::Terms, Vec<Order>) {
        let clocks = self.trends.read(v, pid);
        let (terms, mut orders) = self.borders.review(v, pid, &clocks, self.raid, budget);
        if !self.raid {
            self.finish.review(v, pid, &clocks, &mut self.ai);
            if self.ai.victory_target() == Some(civvis::ai::VictoryTarget::Science)
                && self.ai.forced_target_player().is_none()
                && races::stay_with_industry(v, pid, &clocks)
            {
                self.ai.play_industry_first();
            }
            let finishing = clocks
                .iter()
                .filter_map(|(&i, f)| f.closing.then_some(i))
                .collect();
            orders.extend(growth::spare(v, pid, &finishing, &terms.no_exchange));
            orders.extend(races::respond(v, pid, &clocks));
            orders.extend(ages::window(v, pid));
            orders.extend(opening::civic(v, pid));
            if self.ai.victory_target() == Some(civvis::ai::VictoryTarget::Religion)
                && self.ai.forced_target_player().is_none()
                && !clocks.values().any(|f| f.closing)
            {
                orders.extend(self.finish.prophet_order(v, pid, &orders));
            }
            if !orders
                .iter()
                .any(|o| matches!(o.action, Action::Produce { .. }))
            {
                orders.extend(commerce::prepare(v, pid));
            }
            let spent = orders.iter().any(Order::spends);
            orders.extend(
                growth::orders(v, pid)
                    .into_iter()
                    .filter(|o| !spent || !o.spends()),
            );
            if !orders.iter().any(Order::spends) {
                orders.extend(sites::invest(v, pid));
            }
        }
        (terms, orders)
    }

    // Interception and ordinary defense share the same four inputs.
    // If an order fails on the planning copy, do not chase a new target.
    fn defend(&self, g: &mut Game, pid: usize, available: usize) -> bool {
        let mut left = available.min(4);
        if !self.raid {
            let at = g.log.len();
            let shots = intercept::defend(g, pid, left);
            self.note_moves(g, at, "intercept");
            if shots.refused > 0 {
                return false;
            }
            left -= shots.attempted;
        }
        let at = g.log.len();
        let defense = ffa_tactics::defend(g, pid, left);
        self.note_moves(g, at, "defend");
        defense.refused == 0
    }

    fn press(&self, g: &mut Game, pid: usize, recapture: Option<u32>, assault: bool) {
        let at = g.log.len();
        // A melee unit can take a city. Keep a slot for its mandatory
        // disposition, including on an already open front.
        let available = self.available(g).saturating_sub(1);
        if available == 0 || g.is_finished() {
            return;
        }
        if let Some(city) = recapture {
            ffa_tactics::recover(g, pid, city, available);
            self.note_moves(g, at, "recover_city");
        } else if assault {
            ffa_tactics::assault(g, pid, available);
            self.note_moves(g, at, "press_frontier");
        }
    }

    fn play(&mut self, g: &mut Game, pid: usize, orders: Vec<Order>) {
        for order in orders {
            if self.available(g) == 0 || g.is_finished() {
                break;
            }
            // After a capture all other orders must wait for the city's
            // disposition. Leave that choice to the next planner pass.
            if g.player_city_ids(pid)
                .iter()
                .any(|id| g.cities[id].captured_from.is_some())
            {
                break;
            }
            let index = g.log.len();
            let result = if order.terms_available(g, pid) {
                let result = g.apply(pid, &order.action);
                if result.is_err() {
                    self.borders.refused(g.turn, &order.action);
                }
                result
            } else {
                Err("terms no longer on the menu".into())
            };
            if let Some(notes) = &self.notes {
                notes.record(g.turn, index, order.reason, order.action, result);
            }
        }
    }
}

impl Ai for Player {
    fn uses_player_observation(&self) -> bool {
        self.ai.uses_player_observation()
    }

    fn set_fog_honest(&mut self, _: bool) {
        self.ai.set_fog_honest(true);
    }

    fn take_turn(&mut self, g: &mut Game, pid: usize) {
        let turn = g.turn;
        let mark = g.log.len();
        let available = self.available(g);
        let can_press = self.defend(g, pid, available);
        if g.is_finished() || !g.players[pid].alive {
            return;
        }

        let (terms, orders) = self.plan(&g.player_decision_view(pid), pid, self.available(g));
        let (recapture, assault) = (terms.recover_city, terms.assault);
        terms.apply(g);
        if can_press {
            self.press(g, pid, recapture, assault);
        }
        let drill = self.raid && orders.iter().any(|o| o.reason == "raid_drill");
        self.play(g, pid, orders);
        if drill && can_press && g.at_war_with_a_major(pid) {
            self.press(g, pid, None, true);
        }
        if !g.is_finished() {
            let limit = self.limit(turn);
            super::hand::play(g, pid, limit, |copy| {
                if self.raid {
                    self.ai.take_turn(copy, pid);
                } else {
                    clock::fit(copy, pid, &mut self.ai, limit);
                }
            });
        }
        table::Terms::restore(g);
        // Record our own submitted approaches, including those from
        // the regular planner. No response or receipt is assumed.
        for (_, action) in g
            .log
            .since(mark)
            .take(available)
            .take_while(|(owner, _)| *owner == pid)
        {
            self.borders.attempted(turn, action);
        }
    }
}

#[cfg(test)]
mod tests;
