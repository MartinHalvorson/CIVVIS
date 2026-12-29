//! A military advantage has to buy something before a third party finishes.
//! Reprice each visible border on every turn. Maintain our own record of
//! how long we have been fighting, even when the combat journal is off.
use super::{races::Finish, Action, Game, Order};
use civvis::game::{ActionFamilies, ActionGate};
mod column;
mod targets;
use std::any::Any;
use std::collections::{BTreeMap, BTreeSet};
use targets::{capture, cover, home_spread, objective, Home};

#[derive(Clone, Copy, Default, Debug)]
struct Front {
    observed: u32,
    last_breach: u32,
    best_damage: i32,
    initial_losses: u32,
}

#[derive(Default)]
pub(super) struct Borders {
    muster: Option<u32>,
    fronts: BTreeMap<usize, Front>,
    contacts: BTreeMap<usize, Contact>,
    held: BTreeMap<u32, Home>,
}

// Remember only our own approaches and public expiry dates. No opponent
// response is inferred until we see a pact, an end to the war, or neither.
#[derive(Default)]
struct Contact {
    expires: Option<u32>,
    last_pact: Option<u32>,
    last_swap_refusal: Option<u32>,
    last_peace: Option<u32>,
}

impl Contact {
    fn update(&mut self, v: &Game, pid: usize, j: usize) {
        let until = v.players[pid]
            .friends_until
            .get(&j)
            .copied()
            .into_iter()
            .chain(v.alliance_with(pid, j).map(|a| a.ends))
            .chain(v.peace_treaty_until(pid, j))
            .max();
        if let Some(end) = until.filter(|&t| t > v.turn) {
            self.expires = Some(end);
            self.last_pact = None;
        }
        if !v.is_at_war(pid, j) {
            self.last_peace = None;
        }
        for offer in v
            .pending_deals
            .iter()
            .filter(|o| o.from == pid && o.to == j)
        {
            if offer.peace {
                self.last_peace = Some(v.turn);
            }
            if offer.friendship || offer.alliance.is_some() {
                self.last_pact = Some(v.turn);
            }
        }
    }
}

#[derive(Clone, Default, Debug)]
pub(super) struct Terms {
    before: Option<Box<dyn ActionGate>>,
    decline: BTreeSet<u32>,
    pub(super) assault: bool,
    pub(super) recover_city: Option<u32>,
    defer_pact: BTreeSet<usize>,
    pub(super) no_exchange: BTreeSet<usize>,
    defer_peace: BTreeSet<usize>,
    training: BTreeMap<u32, civvis::game::Item>,
    waiting: BTreeMap<u32, Option<civvis::Pos>>,
    no_war: BTreeSet<usize>,
    no_pact: BTreeSet<usize>,
    no_access: BTreeSet<usize>,
}

impl Terms {
    // Accept an ordinary peace without waiting through our request
    // cooldown. A new lock on access, war or friendship is a separate
    // decision. Leave other negotiations to the standard planner.
    fn replies(
        &mut self,
        v: &Game,
        pid: usize,
        talks: &[Action],
        exits: &mut BTreeSet<usize>,
    ) -> Vec<Order> {
        let mut orders = Vec::new();
        for d in v.pending_deals.iter().filter(|d| d.to == pid) {
            let partner = d.from;
            let decline = (d.friendship || d.alliance.is_some()) && self.no_pact.contains(&partner)
                || (d.open_borders
                    || d.trade
                        .as_ref()
                        .is_some_and(|deal| deal.request.open_borders))
                    && self.no_access.contains(&partner)
                || d.joint_war_target.is_some_and(|j| self.no_war.contains(&j));
            if decline {
                self.decline.insert(d.id);
                orders.push(Order::new(
                    Action::RejectDeal { deal: d.id },
                    "decline_lock",
                ));
            } else if d.peace
                && talks.contains(&Action::AcceptDeal { deal: d.id })
                && exits.contains(&partner)
                && d.trade.is_none()
                && !d.open_borders
                && !d.friendship
                && d.alliance.is_none()
                && d.joint_war_target.is_none()
                && d.promise.is_none()
                && d.request_gold == 0.
                && d.request_gpt == 0.
            {
                exits.remove(&partner);
                orders.push(Order::new(Action::AcceptDeal { deal: d.id }, "accept_exit"));
            }
        }
        orders
    }

    // Only the active player's orders are choices. Other players' automatic
    // trades use the same host response in both arms of the experiment.
    pub fn apply(mut self, g: &mut Game) {
        self.before = g.host_gate.take();
        g.host_gate = Some(Box::new(self));
    }
    pub fn restore(g: &mut Game) {
        if let Some(active) = g.host_gate.take() {
            let boxed = active
                .into_any()
                .downcast::<Self>()
                .expect("there is one active table review");
            g.host_gate = boxed.before;
        }
    }
    fn reason(&self, a: &Action) -> Option<&'static str> {
        match a {
            Action::Produce { city, item }
                if self.training.get(city).is_some_and(|x| x != item) =>
            {
                Some("complete current training")
            }
            Action::Move { unit, to } | Action::MoveTo { unit, to }
                if self
                    .waiting
                    .get(unit)
                    .is_some_and(|slot| *slot != Some(*to)) =>
            {
                Some("wait for support")
            }
            Action::Swap { unit, other }
                if self.waiting.contains_key(unit) || self.waiting.contains_key(other) =>
            {
                Some("wait for support")
            }
            Action::DeclareWar { player } | Action::DeclareWarWithCasusBelli { player, .. }
                if self.no_war.contains(player) =>
            {
                Some("no attainable war objective")
            }
            Action::ProposeJointWar { target, .. } if self.no_war.contains(target) => {
                Some("no joint war objective")
            }
            Action::ProposeDeal {
                player,
                peace: true,
                ..
            }
            | Action::PeaceTerms { player, .. }
                if self.defer_peace.contains(player) =>
            {
                Some("wait before asking for peace again")
            }
            Action::ProposeDeal {
                player,
                friendship,
                alliance,
                open_borders,
                ..
            } if (*friendship || alliance.is_some())
                && (self.no_pact.contains(player) || self.defer_pact.contains(player))
                || *open_borders && self.no_access.contains(player) =>
            {
                Some("keep this border independent")
            }
            Action::Trade {
                player,
                offer,
                request,
            } if self.no_exchange.contains(player)
                && !offer.resources.is_empty()
                && !request.resources.is_empty() =>
            {
                Some("do not repeat a declined swap")
            }
            Action::Trade { player, offer, .. } | Action::PeaceTerms { player, offer, .. }
                if offer.open_borders && self.no_access.contains(player) =>
            {
                Some("decline tourist access")
            }
            Action::AcceptDeal { deal } if self.decline.contains(deal) => {
                Some("decline the pending terms")
            }
            _ => None,
        }
    }
}

// Installed only on the acting seat's disposable planning board. The
// assessment comes from that seat's observation. Its own pending offers
// can change during the turn. Never weaken an existing rule or refusal.
impl ActionGate for Terms {
    fn refuses(&mut self, g: &mut Game, pid: usize, a: &Action) -> Option<&'static str> {
        // The first offer might come from our front review, the next
        // from the ordinary planner. A pending request isn't permission
        // to send another copy to the same leader.
        if let Action::ProposeDeal {
            player,
            peace: true,
            ..
        }
        | Action::PeaceTerms { player, .. } = a
        {
            if g.peace_offer_waits(pid, *player) {
                return Some("already waiting for a peace answer");
            }
        }
        self.reason(a).or_else(|| {
            self.before
                .as_mut()
                .and_then(|prior| prior.refuses(g, pid, a))
        })
    }
    fn clone_box(&self) -> Box<dyn ActionGate> {
        Box::new(self.clone())
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn into_any(self: Box<Self>) -> Box<dyn Any> {
        self
    }
}

impl Borders {
    // A failed local request spends this opportunity. Do not infer why it
    // failed or read the eventual host receipt. In particular a refused
    // resource swap has no bearing on our ability to make peace.
    pub fn refused(&mut self, turn: u32, a: &Action) {
        self.attempted(turn, a);
        if let Action::Trade {
            player,
            offer,
            request,
        } = a
        {
            if !offer.resources.is_empty() && !request.resources.is_empty() {
                self.contacts.entry(*player).or_default().last_swap_refusal = Some(turn);
            }
        }
    }
    pub fn attempted(&mut self, turn: u32, a: &Action) {
        match a {
            Action::ProposeDeal {
                player,
                peace: true,
                ..
            }
            | Action::PeaceTerms { player, .. } => {
                self.contacts.entry(*player).or_default().last_peace = Some(turn);
            }
            Action::ProposeDeal {
                player,
                friendship,
                alliance,
                ..
            } if *friendship || alliance.is_some() => {
                self.contacts.entry(*player).or_default().last_pact = Some(turn);
            }
            _ => {}
        }
    }
    pub fn review(
        &mut self,
        v: &Game,
        pid: usize,
        table: &BTreeMap<usize, Finish>,
        raid: bool,
        remaining: usize,
    ) -> (Terms, Vec<Order>) {
        let mut terms = Terms::default();
        let mut exits = BTreeSet::new();
        let mut secure = None;
        let mut renew = None;
        let mut guard = None;
        let mut closest = i32::MAX;
        let mut strike = None;
        let own = v.military_power(pid);
        let own_finish = table.get(&pid).copied().unwrap_or_default();
        let fighting = v.at_war_with_a_major(pid);
        // The host reports what we can offer or accept this turn. Its
        // internal war start date does not come with the player view.
        let talks = if fighting {
            v.legal_actions_within(pid, ActionFamilies::DIPLOMACY | ActionFamilies::DEALS)
        } else {
            Vec::new()
        };
        terms.recover_city = self.recovery(v, pid, own_finish.soon && !raid);
        let rivals = table.keys().copied().filter(|&j| j != pid);
        let sole_front = rivals
            .clone()
            .filter(|&other| v.is_at_war(pid, other))
            .count()
            == 1;
        let powers = rivals
            .clone()
            .map(|j| (j, v.military_power(j)))
            .collect::<Vec<_>>();
        for (j, power) in powers.iter().copied() {
            let clock = table[&j];
            let contact = self.contacts.entry(j).or_default();
            contact.update(v, pid, j);
            let recent =
                |last: Option<u32>, window| last.is_some_and(|t| v.turn.saturating_sub(t) < window);
            if recent(contact.last_swap_refusal, 15) {
                terms.no_exchange.insert(j);
            }
            if recent(contact.last_pact, 12) {
                terms.defer_pact.insert(j);
            }
            if recent(contact.last_peace, 5) {
                terms.defer_peace.insert(j);
            }
            let war = v.is_at_war(pid, j);
            let outside = table
                .iter()
                .any(|(&other, r)| other != j && other != pid && r.closing);
            let third_strong = powers.iter().any(|&(k, s)| k != j && s > own * 1.35);
            let developing = v.player_city_ids(pid).len() < 6 && v.turn < 65;
            let pressure_test = raid && (32..=65).contains(&v.turn);
            let goal = objective(v, pid, j);
            let ratio = own / power.max(1.);
            let incoming = home_spread(v, pid, j);
            let can_deny = clock.converts || incoming || clock.soon && goal.reach;
            let abandon = own_finish.soon || outside || third_strong || developing;
            let objective = goal.can_take && (ratio > 1.10 || clock.closing)
                || goal.can_raid && ratio > 1.40 && !abandon;
            if clock.tourism {
                terms.no_access.insert(j);
            }
            if war {
                let losses = v.units_lost_to_seat(pid, j);
                let front = self.fronts.entry(j).or_insert(Front {
                    initial_losses: losses,
                    observed: v.turn,
                    last_breach: v.turn,
                    best_damage: 0,
                });
                if goal.damage > front.best_damage {
                    front.last_breach = v.turn;
                    front.best_damage = goal.damage;
                }
                let elapsed = v.turn.saturating_sub(front.observed);
                if !talks.contains(&Action::offer_peace(j)) {
                    terms.defer_peace.insert(j);
                }
                if terms
                    .recover_city
                    .is_some_and(|id| v.cities[&id].owner == j)
                {
                    terms.defer_peace.insert(j);
                    continue;
                }
                let spent = losses.saturating_sub(front.initial_losses) >= 2
                    || v.turn.saturating_sub(front.last_breach) >= 6;
                // Sustain only the original prepared front. Ordinary
                // exits resume on loss of support, sight or progress.
                if raid && sole_front && !spent && column::maintain(v, pid, j, self.muster) {
                    terms.assault = true;
                    terms.defer_peace.insert(j);
                } else if !can_deny
                    && !(goal.can_take && goal.damage > 65)
                    && (spent || abandon || !objective && elapsed >= 5)
                {
                    exits.insert(j);
                } else if sole_front
                    && goal.reach
                    && (raid
                        || goal.can_take && goal.damage >= 65
                        || can_deny
                        || objective && !abandon && !spent)
                {
                    terms.assault = true;
                }
                continue;
            }
            // A one-turn peace can expire before the next opening. Only
            // reconsider a front on the first neutral observation.
            let just_ended = self.fronts.remove(&j).is_some();
            if guard.is_none() && !fighting {
                let expiry = contact
                    .expires
                    .is_some_and(|t| t >= v.turn && t <= v.turn + 2);
                if expiry {
                    guard = cover(v, pid, j, false);
                } else if just_ended
                    && !raid
                    && !v.are_friends(pid, j)
                    && !v.are_allied(pid, j)
                    && v.peace_treaty_until(pid, j).is_none()
                {
                    guard = cover(v, pid, j, true);
                }
            }
            // The training seat must earn its declaration on the border.
            if raid && v.turn <= 65
                || !can_deny && (!objective || fighting || abandon && !clock.closing)
            {
                terms.no_war.insert(j);
            }
            // Existing friendships remain binding. Review even if expiry is
            // imminent, so the first request on the next turn has a price.
            if clock.closing || can_deny || pressure_test || objective && !abandon {
                terms.no_pact.insert(j);
            }
            if v.are_friends(pid, j)
                || v.are_allied(pid, j)
                || v.peace_treaty_until(pid, j).is_some()
            {
                continue;
            }
            if strike.is_none()
                && !raid
                && !fighting
                && !own_finish.soon
                && (!abandon || clock.soon)
                && goal.can_take
                && goal.damage >= 182
                && !terms.no_war.contains(&j)
            {
                strike = capture(v, pid, j);
                if strike.is_some() {
                    terms.no_pact.insert(j);
                }
            }
            if !terms.no_pact.contains(&j)
                && !terms.defer_pact.contains(&j)
                && recent(contact.expires.filter(|&t| t <= v.turn), 2)
                && goal.nearest.is_some_and(|d| d <= 12)
                && (fighting || ratio < 1.15 || own_finish.closing)
            {
                renew = Some(j);
            }
            if let Some(d) = goal.nearest {
                if !terms.no_pact.contains(&j)
                    && !terms.defer_pact.contains(&j)
                    && d <= 10
                    && d < closest
                    && (fighting || ratio < 0.9 || own_finish.closing)
                {
                    secure = Some(j);
                    closest = d;
                }
            }
        }
        let mut orders = terms.replies(v, pid, &talks, &mut exits);
        exits.retain(|j| !terms.defer_peace.contains(j));
        if let Some(plan) = strike {
            // Count the mandatory disposition as well as the declaration
            // and attack. The regular planner must make that choice within
            // the limit. Do not rely on the host to keep a city for free.
            if orders.len() + plan.len() < remaining {
                orders.extend(plan);
                return (terms, orders);
            }
            if let Action::DeclareWar { player } = plan[0].action {
                terms.no_war.insert(player);
            }
        }
        if let Some(guard) = guard {
            // Keep the ordinary walk from undoing a new garrison this turn.
            // A strike or a full queue must never reserve an unused soldier.
            if orders.len() < remaining {
                if let Order {
                    action: Action::MoveTo { unit, to },
                    reason: "postwar_guard",
                } = &guard
                {
                    terms.waiting.insert(*unit, Some(*to));
                }
            }
            orders.push(guard);
        }
        let pressure = if raid && !fighting && (22..=65).contains(&v.turn) {
            // If the force is still preparing, let the ordinary Siege
            // planner handle the remaining inputs with no forced war.
            let Some(player) = self.prepare(v, pid, remaining, &mut terms, &mut orders) else {
                return (terms, orders);
            };
            terms.no_war.remove(&player);
            terms.no_pact.insert(player);
            Some(player)
        } else {
            None
        };
        let secure = renew.or(secure.filter(|_| v.turn.is_multiple_of(4)));
        if !exits.is_empty() || pressure.is_some() || secure.is_some() {
            let legal = if fighting {
                talks
            } else {
                v.legal_actions_within(pid, ActionFamilies::DIPLOMACY)
            };
            let exit = legal.iter().find(|a| {
                matches!(a, Action::ProposeDeal { player, peace: true, .. }
                    if exits.contains(player))
            });
            let drill = legal
                .iter()
                .find(|a| matches!(a, Action::DeclareWar { player } if pressure == Some(*player)));
            let pact = legal.iter().find(|a| {
                matches!(a, Action::ProposeDeal {
                    player, friendship: true, alliance: None, ..
                } if secure == Some(*player))
            });
            if let Some(peace) = exit {
                orders.push(Order::new(peace.clone(), "offer_exit"));
            } else if let Some(war) = drill {
                orders.push(Order::new(war.clone(), "raid_drill"));
            } else if let Some(pact) = pact {
                orders.push(Order::new(
                    pact.clone(),
                    if renew.is_some() {
                        "renew_flank"
                    } else {
                        "secure_flank"
                    },
                ));
            }
        }
        (terms, orders)
    }
}
