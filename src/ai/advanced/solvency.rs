//! Two opt-in genes against the bankruptcy spiral.
//!
//! `solvent-or-hold`: while income is not positive nothing may raise the
//! army's upkeep or trade a protection away. The Domination modernizer keeps
//! the upkeep-reserve floor and skips an upgrade whose added upkeep would
//! take income below zero; the policy pass keeps an amenity card (Liberalism,
//! Retainers, …) or an upkeep card (Conscription, Levée en Masse) unless the
//! card replacing it is of the same kind.
//!
//! `bankruptcy-exits-the-drain`: while the treasury holds less than one turn
//! of the deficit, the empire leaves the drain itself. The policy pass puts
//! the gold cards that pay first, an extra surplus-sale pass sells spare
//! luxury and strategic copies every turn, and if income is still negative
//! the cheapest units to lose are disbanded until it is not — never a siege
//! gun, an air unit, a unit an active siege needs, or a city's garrison.
//!
//! `bankruptcy-exits-the-drain-2`: the same levers, entered while the
//! treasury holds less than [`DRAIN_RUNWAY_TURNS`] turns of the deficit.
//! Stop disbanding when the remaining deficit fits that budget. Keep
//! every unit within [`DRAIN_FRONT_RADIUS`] of a visible soldier of an
//! empire at war with us. Live Deity `civvis-20261105T111305Z` t194: income
//! fell from +11.8 to -76.6 in one turn, leaving 243 Gold, 3.2 turns. Version
//! one waits for under one turn, and the recovery queue started a Bank. Gold
//! hit 0 at t199, the bankruptcy amenity charge reached -6 then -13 a city,
//! and science fell from 352 to 151 as the space race needed it (also
//! `civvis-20261105T080206Z`, bankrupt t145-155). The seat was at war with
//! England at 3.3x our power, so units holding the front stay: interior units
//! go first, and if the cards and sales cannot close the gap the front keeps
//! its army.
//!
//! **Why (10-14, two Emperor passers lost after the t150 gate).** With gold at
//! 0 and income negative the host charges `amenities_bankruptcy` in every city
//! (1 + one per 10 Gold of deficit): 20 → 30 → 50 across 083713Z's ten cities
//! and 60 → 120 across 100910Z's twelve. Every city went Unhappy, the yield
//! penalty cost 40-90 Gold a turn, and the host disbanded the COSTLIEST units
//! first (`Game::settle_gold_budget`): 29 → 15 and 38 → 14 units. A +216 Gold
//! sale at 083713Z t161 lifted the drain the same turn and took the Unhappy
//! cities from 10 to 1. Income had turned negative through upkeep nobody
//! priced: 083713Z's unit bill went 30 → 70 (t128 → t145) on 24 → 30 units as
//! "Modernizing a standing Domination unit … keep 30 Gold" read only the
//! treasury, and while broke the policy pass traded Liberalism (−10
//! amenities) for a conquest card.

use super::*;
use crate::shared_sort::SharedSort;

/// Surplus sales a drained turn adds to the ordinary pass.
pub(crate) const DRAIN_SALES_PER_TURN: usize = 2;

/// Units the drain may disband in one turn; the next turn re-reads income.
pub(crate) const DRAIN_DISBANDS_PER_TURN: usize = 3;

/// A gold card estimated below this many Gold a turn is not slotted for the drain.
pub(crate) const DRAIN_CARD_MIN_GOLD: f64 = 2.0;

/// `bankruptcy-exits-the-drain-2`: turns of the deficit the treasury must
/// cover before the drain stands down. Version one is one turn.
pub(crate) const DRAIN_RUNWAY_TURNS: f64 = 5.0;

/// `bankruptcy-exits-the-drain-2`: tiles from a visible soldier of an empire
/// at war with us inside which no unit is disbanded.
pub(crate) const DRAIN_FRONT_RADIUS: i32 = 6;

impl AdvancedAi {
    /// `solvent-or-hold`: income is not positive.
    pub(super) fn solvency_guard(&self, g: &Game, pid: usize) -> bool {
        self.solvent_or_hold && g.players[pid].gold_per_turn <= 0.0
    }

    /// The protection a card gives under `solvent-or-hold`: "amenity" for a
    /// positive amenity effect, "upkeep" for a unit maintenance discount.
    pub(super) fn solvency_card_kind(g: &Game, card: &str) -> Option<&'static str> {
        let spec = g.rules.policies.get(card)?;
        if spec
            .effects
            .iter()
            .any(|(effect, value)| effect.contains("amenit") && *value > 0.0)
        {
            return Some("amenity");
        }
        (spec
            .effects
            .get("unit_maintenance_discount")
            .copied()
            .unwrap_or(0.0)
            > 0.0)
            .then_some("upkeep")
    }

    /// Whether `solvent-or-hold` keeps `current` against `incoming`, with the
    /// incoming card's own estimate. Test convenience for
    /// [`Self::solvency_keeps_card_priced`].
    #[cfg(test)]
    pub(super) fn solvency_keeps_card(
        &self,
        g: &Game,
        pid: usize,
        current: &str,
        incoming: &str,
    ) -> bool {
        self.solvency_keeps_card_priced(g, pid, current, incoming, None)
    }

    /// Whether `solvent-or-hold` keeps `current` against `incoming`. A card
    /// of the same kind may take its slot, and so may a gold card that pays
    /// for what it gives up: the deficit, against an amenity card (income
    /// back above zero ends the bankruptcy drain, worth far more than one
    /// card's amenities), or the card's own upkeep discount, against an
    /// upkeep card. The 10-14 replays held Merchant Confederation (about 41
    /// Gold a turn) behind Civil Prestige without this. `priced` is the
    /// incoming card's Gold a turn when the policy pass already knows it
    /// (Economic Union's wartime marginal: adjacency Gold this estimator
    /// cannot see, which the 10-14 100910Z replay held behind Civil Prestige
    /// at t192); otherwise [`Self::card_gold_estimate`].
    pub(super) fn solvency_keeps_card_priced(
        &self,
        g: &Game,
        pid: usize,
        current: &str,
        incoming: &str,
        priced: Option<f64>,
    ) -> bool {
        if !self.solvency_guard(g, pid) {
            return false;
        }
        let Some(kind) = Self::solvency_card_kind(g, current) else {
            return false;
        };
        if Self::solvency_card_kind(g, incoming) == Some(kind) {
            return false;
        }
        let gold = priced.unwrap_or_else(|| Self::card_gold_estimate(g, pid, incoming));
        match kind {
            "amenity" => gold < DRAIN_CARD_MIN_GOLD.max(-g.players[pid].gold_per_turn),
            _ => gold <= Self::upkeep_card_value(g, pid, current),
        }
    }

    /// The Gold a turn a card's unit maintenance discount saves on our army.
    pub(super) fn upkeep_card_value(g: &Game, pid: usize, card: &str) -> f64 {
        let discount = g
            .rules
            .policies
            .get(card)
            .and_then(|spec| spec.effects.get("unit_maintenance_discount").copied())
            .unwrap_or(0.0);
        let paying = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| {
                let spec = &g.rules.units[g.units[uid].kind];
                spec.class == "military" && spec.maintenance > 0.0
            })
            .count() as f64;
        discount * paying
    }

    /// The Gold a turn `card` takes off our unit bill, priced as the host
    /// charges it: each unit's own bill (`GetUnitMaintenance` where the host
    /// exported one) less every discount, never under zero. A slotted card
    /// reads what giving it up would cost. Zero for a card that costs
    /// amenities, as in [`Self::card_gold_estimate`].
    pub(super) fn upkeep_card_saving(g: &Game, pid: usize, card: &str) -> f64 {
        let Some(spec) = g.rules.policies.get(card) else {
            return 0.0;
        };
        let off = spec
            .effects
            .get("unit_maintenance_discount")
            .copied()
            .unwrap_or(0.0);
        if off <= 0.0
            || g.is_arena()
            || spec
                .effects
                .iter()
                .any(|(effect, value)| effect.contains("amenit") && *value < 0.0)
        {
            return 0.0;
        }
        let now = g.unit_maintenance_discount(pid);
        let slotted = g.players[pid]
            .policies
            .iter()
            .any(|held| held.as_str() == card);
        let without = if slotted { now - off } else { now };
        g.player_unit_ids(pid)
            .into_iter()
            .map(|uid| &g.units[&uid])
            .filter(|unit| unit.levied_from.is_none())
            .map(|unit| {
                let bill = g
                    .host_unit_facts
                    .get(&unit.id)
                    .and_then(|facts| facts.maintenance)
                    .unwrap_or_else(|| {
                        Game::formation_upkeep(&g.rules.units[unit.kind], unit.formation)
                    });
                Game::upkeep_after(bill, without) - Game::upkeep_after(bill, without + off)
            })
            .sum()
    }

    /// The Gold a turn a card is estimated to pay: trade Gold by our routes,
    /// Gold per envoy, capital Gold. Zero for a card whose Gold this cannot
    /// estimate or that costs amenities.
    pub(super) fn card_gold_estimate(g: &Game, pid: usize, card: &str) -> f64 {
        let Some(spec) = g.rules.policies.get(card) else {
            return 0.0;
        };
        if spec
            .effects
            .iter()
            .any(|(effect, value)| effect.contains("amenit") && *value < 0.0)
        {
            return 0.0;
        }
        let effect = |key: &str| spec.effects.get(key).copied().unwrap_or(0.0);
        let routes = g.routes.iter().filter(|route| route.owner == pid).count() as f64;
        let envoys: f64 = g.players[pid]
            .envoys
            .iter()
            .map(|(_, placed)| (*placed).max(0) as f64)
            .sum();
        let capital = g
            .player_city_ids(pid)
            .into_iter()
            .any(|cid| g.cities[&cid].is_capital);
        effect("trade_gold") * routes
            + effect("gold_per_envoy") * envoys
            + if capital { effect("capital_gold") } else { 0.0 }
    }

    /// The estimated Gold a turn an upgrade adds after the per-unit discount.
    /// A native current bill already includes formation. The successor's bill
    /// remains modeled; no native successor maintenance quote is exported.
    pub(super) fn upgrade_upkeep_delta(g: &Game, uid: u32, target: Name) -> f64 {
        let Some(unit) = g.units.get(&uid) else {
            return 0.0;
        };
        let Some(successor) = g.rules.units.get(&target) else {
            return 0.0;
        };
        if g.is_arena() {
            return 0.0;
        }
        let old = g
            .host_unit_facts
            .get(&uid)
            .and_then(|facts| facts.maintenance)
            .unwrap_or_else(|| Game::formation_upkeep(&g.rules.units[unit.kind], unit.formation))
            .max(0.0);
        let new = Game::formation_upkeep(successor, unit.formation);
        let discount = g.unit_maintenance_discount(unit.owner);
        // The zero floor applies to EACH bill. Subtracting gross maintenance
        // first overprices upgrades from units already covered by the card.
        // A card that adds to upkeep is a discount below zero: it cancels,
        // except for a free unit that becomes one with a bill.
        Game::upkeep_after(new, discount) - Game::upkeep_after(old, discount)
    }

    /// Whether `bankruptcy-exits-the-drain-2` is active: explicitly armed, or
    /// auto-armed on large No-Barbarians planning boards.
    fn drain_v2_active(&self, g: &Game, pid: usize) -> bool {
        self.bankruptcy_exits_the_drain_2
            || self.large_no_barbarians_planning_game(g)
            || self.wing_is_paid_first(g, pid)
    }

    /// `bankruptcy-exits-the-drain`: income is negative and the treasury holds
    /// less than one turn of it; under version two (and large No-Barbarians
    /// planning boards), less than [`DRAIN_RUNWAY_TURNS`] turns.
    pub(super) fn drained(&self, g: &Game, pid: usize) -> bool {
        let player = &g.players[pid];
        let v2 = self.drain_v2_active(g, pid);
        let runway = if v2 { DRAIN_RUNWAY_TURNS } else { 1.0 };
        (self.bankruptcy_exits_the_drain || v2)
            && player.gold_per_turn < 0.0
            && player.gold < -player.gold_per_turn * runway
    }

    /// `bankruptcy-exits-the-drain-2`: whether `uid` holds the front, with a
    /// visible soldier of an empire at war with `pid` within
    /// [`DRAIN_FRONT_RADIUS`]. Always false under version one.
    pub(super) fn drain_spares_the_front(&self, g: &Game, pid: usize, uid: u32) -> bool {
        if !self.drain_v2_active(g, pid) {
            return false;
        }
        let at = g.units[&uid].pos;
        g.units.values().any(|other| {
            other.owner != pid
                && g.is_at_war(pid, other.owner)
                && g.rules.units[other.kind].class == "military"
                && g.unit_visible_to(other.id, pid)
                && g.wdist(other.pos, at) <= DRAIN_FRONT_RADIUS
        })
    }

    /// The gold cards worth slotting while drained, best first, with their
    /// estimated Gold a turn: trade Gold by our routes, capital Gold, Gold per
    /// envoy, and the unit upkeep the card saves. Cards whose Gold this cannot
    /// estimate, or that cost amenities, are left to the ordinary portfolio.
    ///
    /// The upkeep counts since 2026-12-22. Live Immortal
    /// `civvis-t12-20261222T173518Z` t77 reviewed its deck at -3.4 Gold a turn
    /// with 11 Gold: Caravansaries (about 2) went first, Conscription stayed
    /// behind Urban Planning, and t79 disbanded three of six Archers. War came
    /// at t86 and three of six cities fell by t100. In 68 six-player games on
    /// Emperor and above since 2026-12-20, 7 of the 11 free windows in a drain
    /// with an upkeep card on offer passed it over; it saved a median 9 Gold a
    /// turn there against a deficit of 5.
    pub(super) fn drain_gold_cards(&self, g: &Game, pid: usize) -> Vec<(&'static str, f64)> {
        if !self.drained(g, pid) {
            return Vec::new();
        }
        let available: FastSet<Name> = g.available_policies(pid).into_iter().collect();
        let mut cards: Vec<(&'static str, f64)> = g
            .rules
            .policies
            .iter()
            .filter(|(name, _)| {
                available.contains(*name) || g.players[pid].policies.contains(*name)
            })
            .map(|(name, _)| {
                (
                    name.as_str(),
                    Self::card_gold_estimate(g, pid, name.as_str())
                        + Self::upkeep_card_saving(g, pid, name.as_str()),
                )
            })
            .filter(|(_, gold)| *gold >= DRAIN_CARD_MIN_GOLD)
            .collect();
        cards.sort_by_shared(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(b.0)));
        cards
    }

    /// Whether a strategic sale is safe against handing late military fuel
    /// (Uranium anywhere Domination is enabled, or Oil/Aluminum to our Conquest
    /// target or sole duel rival) to an enemy.
    pub(super) fn military_strategic_deal_allowed(
        &self,
        g: &Game,
        pid: usize,
        deal: &crate::game::QuickDeal,
    ) -> bool {
        if deal.direction != "sell" || deal.category != "strategic" {
            return true;
        }
        if deal.item == "uranium" && g.victory_conditions.domination {
            return false;
        }
        if self.plays_planning_rules() {
            let item = deal.item.as_str();
            if matches!(item, "coal" | "oil" | "uranium") {
                let needs_grid_fuel = g.player_city_ids(pid).into_iter().any(|cid| {
                    let city = &g.cities[&cid];
                    g.city_power_demand(city) > g.city_power_supply(city)
                        || (item == "coal"
                            && (city.buildings.iter().any(|b| {
                                g.building_is_family(*b, crate::name!("factory"))
                                    || g.building_is_family(*b, crate::name!("coal_power_plant"))
                            })))
                        || (item == "oil"
                            && city
                                .buildings
                                .iter()
                                .any(|b| g.building_is_family(*b, crate::name!("oil_power_plant"))))
                        || (item == "uranium"
                            && city.buildings.iter().any(|b| {
                                g.building_is_family(*b, crate::name!("nuclear_power_plant"))
                            }))
                });
                if needs_grid_fuel {
                    return false;
                }
            }
            if item == "aluminum" && g.victory_conditions.science {
                let spaceport = crate::name!("spaceport");
                let own_space_race = g.players[pid].techs.contains(&crate::name!("rocketry"))
                    || g.player_city_ids(pid).into_iter().any(|cid| {
                        let city = &g.cities[&cid];
                        g.city_has_district_family(city, spaceport)
                            || city.queue.iter().any(|queued| {
                                matches!(queued, Item::District { district, .. }
                                    if g.district_family(*district) == spaceport)
                            })
                    });
                let rival_in_space_race = !g.players[deal.partner].science_projects.is_empty();
                if own_space_race || rival_in_space_race {
                    return false;
                }
            }
        }
        let modern_fuel = matches!(deal.item.as_str(), "oil" | "aluminum" | "uranium");
        if !modern_fuel {
            return true;
        }
        let is_sole_rival = super::duel_lead_keeps_the_offensive::two_major_world(g, pid);
        let is_conquest_target = self
            .plan
            .as_ref()
            .is_some_and(|plan| plan.target_player == Some(deal.partner));
        let domination_seat = self.active_victory_target(g) == Some(VictoryTarget::Domination);
        !(is_sole_rival || is_conquest_target || domination_seat)
    }

    /// `bankruptcy-exits-the-drain`, after diplomacy's ordinary trade and
    /// before production and movement: sell surplus copies, then disband the
    /// cheapest units to lose until income stops running negative. Exact
    /// no-op with the gene off or while the treasury covers the deficit.
    pub(super) fn exit_the_drain(&self, g: &mut Game, pid: usize) {
        if !self.drained(g, pid) {
            return;
        }
        let culture_threats = self.culture_trade_threats(g, pid);
        let science_threats = self.science_threat_seats(g, pid);
        for _ in 0..DRAIN_SALES_PER_TURN {
            if !self.drained(g, pid) {
                break;
            }
            let best = g
                .quick_deals(pid)
                .into_iter()
                .filter(|deal| {
                    deal.direction == "sell"
                        && matches!(deal.category.as_str(), "luxury" | "strategic")
                        && deal.my_value >= 2.0
                        && deal.partner_value >= 2.0
                        && self.culture_deal_allowed(deal, &culture_threats)
                        && self.science_denial_deal_allowed(deal, &science_threats)
                        && self.military_strategic_deal_allowed(g, pid, deal)
                })
                .max_by(|a, b| {
                    a.my_value
                        .total_cmp(&b.my_value)
                        .then(b.partner.cmp(&a.partner))
                        .then(b.item.cmp(&a.item))
                });
            let Some(deal) = best else {
                break;
            };
            let (item, partner) = (deal.item.clone(), deal.partner);
            let (lump, per_turn) = (deal.request.gold, deal.request.gold_per_turn);
            let (gold, income) = (g.players[pid].gold, g.players[pid].gold_per_turn);
            if !self.base.close_quick_deal(g, pid, deal) {
                break;
            }
            think!(self.journal(), Diplomacy, Decision,
                "Selling {} to {} to leave the bankruptcy drain",
                crate::reasoning::plain(&item), g.players[partner].civ;
                "bankruptcy-exits-the-drain: {gold:.0} Gold at {income:+.1} a turn; \
                 asking about {lump:.0} Gold and {per_turn:+.1} a turn");
        }
        if !self.drained(g, pid) {
            return;
        }
        // A gold card slotted this turn pays from the next: the host's income
        // does not show it yet, so wait a turn before disbanding for it.
        if self.drain_card_turn.get() == Some(g.turn) {
            think!(self.journal(), Military, Detail,
                "Waiting a turn before disbanding";
                "bankruptcy-exits-the-drain: a gold card slotted this turn pays from the next");
            return;
        }
        // Each fresh native board may ask again in the same turn. Only
        // confirmed disbands from this seat spend the turn's allowance.
        let spent = crate::mirror::military_disbands_this_turn(g, pid);
        let remaining = DRAIN_DISBANDS_PER_TURN.saturating_sub(spent);
        if remaining == 0 {
            return;
        }
        let v2 = self.drain_v2_active(g, pid);
        let mut income = g.players[pid].gold_per_turn;
        let mut candidates: Vec<(f64, u32, f64)> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter_map(|uid| {
                let unit = &g.units[&uid];
                let spec = &g.rules.units[unit.kind];
                // ReportScreen.lua:306,314-341 charges the per-type/formation
                // bill, then subtracts GetMaintDiscountPerUnit with a zero
                // floor. The native bill already includes formation. Price
                // the same effective cost as Game::unit_gold_maintenance_cost:
                // a free unit cannot relieve a deficit by being disbanded.
                let base = g
                    .host_unit_facts
                    .get(&uid)
                    .and_then(|facts| facts.maintenance)
                    .unwrap_or_else(|| Game::formation_upkeep(spec, unit.formation))
                    .max(0.0);
                let discount = g.unit_maintenance_discount(pid);
                let upkeep = Game::upkeep_after(base, discount);
                let garrison = g
                    .city_at(unit.pos)
                    .is_some_and(|cid| g.cities[&cid].owner == pid);
                (spec.class == "military"
                    && !spec.siege
                    && spec.domain.as_deref() != Some("air")
                    && upkeep > 0.0
                    && !garrison
                    && g.unit_can_be_disbanded(uid)
                    && !self.siege_needs_the_unit(g, pid, uid)
                    && !self.drain_spares_the_front(g, pid, uid))
                .then(|| {
                    let power = spec.strength.max(spec.ranged_attack_strength())
                        * f64::from(unit.hp.max(1))
                        / 100.0;
                    (power / upkeep, uid, upkeep)
                })
            })
            .collect();
        candidates.sort_by_shared(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        for (_, uid, upkeep) in candidates.into_iter().take(remaining) {
            if income >= 0.0 || (v2 && g.players[pid].gold >= -income * DRAIN_RUNWAY_TURNS) {
                break;
            }
            let kind = g.units[&uid].kind;
            if g.apply(pid, &Action::DisbandUnit { unit: uid }).is_err() {
                continue;
            }
            income += upkeep;
            think!(self.journal(), Military, Decision,
                "Disbanding a {} to leave the bankruptcy drain", crate::reasoning::plain(kind.as_str());
                "bankruptcy-exits-the-drain: {:.0} Gold, income {:+.1} after its {upkeep:.0} upkeep; \
                 the host would disband the costliest units first",
                g.players[pid].gold, income);
        }
    }
}

#[cfg(test)]
mod tests;
