//! `faith-bank-raises-the-chapel` (opt-in): a seat whose Faith bank would buy
//! soldiers, but cannot, builds the building that lets it.
//!
//! In the live ruleset only the Government Plaza's Grand Master's Chapel
//! (`faith_purchase_land_units`) puts land combat units on the host's Faith
//! menu. Theocracy does not: in 30 live T11/T12 games of 2026-12-06/07 the
//! cities' purchase menus quoted a Faith price for no land combat unit except
//! a city-state's Nihang, across 472 Theocracy readings too. (Our engine let
//! Theocracy do it until 2026-12-24.) Their Faith rows were Missionaries,
//! Inquisitors, Gurus, Apostles, Naturalists, Rock Bands and Builders.
//!
//! The spender is already live. `military_faith_spending` (with
//! `war-faith-buys-the-army`) turns the bank into the army on a Conquest or
//! Recovery plan, above a reserve of about 180 Faith. But it only buys what
//! the host sells, and the Chapel is rarely there to make the host sell
//! soldiers:
//! - no ordinary claim queues the Plaza's tier buildings while the war holds
//!   the claims;
//! - so a seat at war, the one that needs the soldiers, never queues the
//!   Chapel.
//!
//! Live Deity duels since 2026-12-05 (39 games):
//! - 20 banked 1,000 Faith or more at some point (median peak 1,054, upper
//!   quartile 4,438);
//! - 17 held 600 or more while at war;
//! - 22 stood a Plaza, but 7 built a first-tier Plaza building and 2 the
//!   Chapel.
//!
//! civvis-t11-20261207T102309Z had its Plaza from turn 40 and a Conquest plan
//! from turn 125. It held 1,380 Faith in Theocracy at turn 160 and 3,990 at
//! turn 240. The host's menu quoted no soldier for Faith, so its only Faith
//! orders were three Great Scientist buyouts. It lost on Score with an army a
//! quarter of the rival's.
//!
//! # The rule
//!
//! With the gene on, on a Conquest or Recovery plan (the spender's own gate),
//! when
//! - the bank holds at least [`CHAPEL_FAITH_BANK`] Faith (the spender's
//!   modelled floor),
//! - no land combat unit is on our Faith purchase list: live, only the host's
//!   own menus count (a city exported without a menu would otherwise answer
//!   through the engine's model, which can be wrong and hide the gap), and
//! - no city of ours holds a Grand Master's Chapel or has a Plaza building at
//!   the head of its queue,
//!
//! then the city holding our Government Plaza puts its next Plaza building at
//! the head of its queue. That is the Warlord's Throne, then the Chapel; a
//! Plaza that already holds another first-tier building goes straight to the
//! Chapel (`BasicAi::plaza_building_item_for`). The displaced item keeps its
//! progress, and routine rescoring leaves the claimed building at the head
//! while the bank still waits on the Chapel (`chapel_claim_holds`). The hold
//! also waives `upkeep-waits-for-the-income` for that building: on captured
//! boards `civvis-t11-20261207T051242Z` t171 and `civvis-t12-20261207T021100Z`
//! t193 the wait set the claimed Warlord's Throne aside for its 1 Gold of
//! upkeep and the governor trained an AT Crew and a Machine Gun instead, with
//! 607 and 604 Faith stranded.
//!
//! The claim waits when:
//! - the building would take more than [`CHAPEL_MAX_STANDARD_TURNS`] standard
//!   turns;
//! - the head is a wonder;
//! - the head finishes this turn;
//! - the city was attacked this turn or last, and its head is a soldier.
//!
//! A seat with no Plaza is left alone. Off, nothing reads it.

use super::*;

/// The Faith a bank must hold before the Chapel is worth a queue: the
/// modelled floor `military_faith_spending` itself starts at.
pub(crate) const CHAPEL_FAITH_BANK: f64 = 600.0;

/// The longest the claimed Plaza building may take, in standard turns (20 on
/// the Online speed the live games run). Captured board
/// `civvis-t11-20261206T164434Z` t174: Pharsalos's Chapel was quoted at 12
/// Online turns with 601 Faith stranded; a bank keeps growing all game (upper
/// quartile peak 4,438), so the Chapel repays more than one displaced build.
pub(crate) const CHAPEL_MAX_STANDARD_TURNS: u32 = 30;

impl AdvancedAi {
    /// Whether a land combat unit can already be bought with Faith. Live, only
    /// the host's purchase menus count: a city whose export carried no menu
    /// says nothing, because the engine's model would answer for it. With
    /// no host menu at all (the simulator) the model's legal purchases answer.
    pub(super) fn faith_buys_a_soldier(&self, g: &Game, pid: usize) -> bool {
        let soldier = |spec: &crate::rules::UnitSpec| {
            spec.class == "military" && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
        };
        let cities = g.player_city_ids(pid);
        if cities
            .iter()
            .any(|cid| g.host_purchasable.contains_key(cid))
        {
            return cities.iter().any(|cid| {
                g.host_purchasable.get(cid).is_some_and(|menu| {
                    g.rules.units.iter().any(|(unit, spec)| {
                        soldier(spec)
                            && menu
                                .get(&Game::production_block_key(&Item::Unit { unit: *unit }))
                                .is_some_and(|entry| entry.faith.is_some())
                    })
                })
            });
        }
        self.legal_purchase_actions(g, pid).iter().any(|action| {
            let Action::Buy { unit, currency, .. } = action else {
                return false;
            };
            currency == "faith" && soldier(&g.rules.units[unit])
        })
    }

    /// Whether `faith-bank-raises-the-chapel` is active on `g`: explicitly
    /// armed, or auto-armed on large No-Barbarians planning boards.
    fn faith_bank_raises_chapel_on(&self, g: &Game) -> bool {
        self.faith_bank_raises_the_chapel || self.large_no_barbarians_planning_game(g)
    }

    /// The Plaza building `faith-bank-raises-the-chapel` would put at the head
    /// of a queue this turn: its city, the item and its turns. `None` with
    /// the gene off.
    pub(super) fn chapel_claim(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> Option<(u32, Item, f64)> {
        if !self.faith_bank_raises_chapel_on(g) || self.base.minor || self.base.barb {
            return None;
        }
        if !matches!(
            plan.strategy,
            GrandStrategy::Conquest | GrandStrategy::Recovery
        ) || g.players[pid].faith < CHAPEL_FAITH_BANK
        {
            return None;
        }
        // A founded Religion seat (assigned or adaptive racing Religion) whose
        // cities are not actively threatened keeps its Faith for Apostles and
        // Missionaries rather than diverting its Plaza city into Warlord's
        // Throne / Grand Master's Chapel.
        let religion_campaign_seat = self.active_victory_target(g) == Some(VictoryTarget::Religion)
            || (self.plays_planning_rules()
                && self.victory_target.is_none()
                && g.victory_conditions.religious
                && self.victory_focus(g, pid).strategy == GrandStrategy::Religion);
        if religion_campaign_seat
            && g.players[pid].religion.is_some()
            && !(self.plays_planning_rules() && self.founder_religion_extinct(g, pid))
            && plan.threatened_city.is_none()
        {
            return None;
        }
        let chapel = crate::name!("grand_masters_chapel");
        let plaza_building = |item: &Item| {
            matches!(item, Item::Building { building }
                if g.rules.buildings[building].district == Some(crate::name!("government_plaza")))
        };
        let cities = g.player_city_ids(pid);
        if cities.iter().any(|cid| {
            let city = &g.cities[cid];
            city.buildings.iter().any(|held| {
                *held == chapel
                    || g.rules
                        .buildings
                        .get(held)
                        .is_some_and(|spec| spec.replaces == Some(chapel))
            }) || city.queue.first().is_some_and(plaza_building)
        }) {
            return None;
        }
        let claim = cities.into_iter().find_map(|cid| {
            let item = BasicAi::plaza_building_item_for(g, pid, cid, false)?;
            let city = &g.cities[&cid];
            let production = g.city_yields(cid).production;
            let turns = g.host_production_turns(cid, &item).unwrap_or_else(|| {
                let remaining =
                    g.item_cost_for_city(pid, cid, &item) - g.item_invested_production(cid, &item);
                remaining.max(0.0) / production.max(0.5)
            });
            if !turns.is_finite() || turns > g.standard_duration(CHAPEL_MAX_STANDARD_TURNS) as f64 {
                return None;
            }
            if let Some(head) = city.queue.first() {
                let wonder = matches!(head, Item::Wonder { .. });
                let finishing = city.production + production + f64::EPSILON
                    >= g.item_cost_for_city(pid, cid, head);
                let soldier = matches!(head, Item::Unit { unit }
                    if g.rules.units[unit].class == "military");
                let attacked =
                    city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 1;
                if wonder || finishing || (soldier && attacked) {
                    return None;
                }
            }
            Some((cid, item, turns))
        })?;
        // Asked last: it prices every city's Faith menu.
        (!self.faith_buys_a_soldier(g, pid)).then_some(claim)
    }

    /// Whether the queue head `item` of `cid` is a Plaza building this gene
    /// still wants: the Plaza's next tier toward the Chapel, on a Conquest or
    /// Recovery plan, with no Chapel standing, no soldier on the Faith menu
    /// and at least half the claim's bank still banked. Routine rescoring
    /// leaves such a head alone. Always false with the gene off.
    pub(super) fn chapel_claim_holds(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        item: &Item,
    ) -> bool {
        // The production valuation asks this of every item through the upkeep
        // wait, so the item's kind is read before anything else.
        let plaza = crate::name!("government_plaza");
        if !self.faith_bank_raises_chapel_on(g)
            || !matches!(item, Item::Building { building }
                if g.rules.buildings.get(building).is_some_and(|spec| spec.district == Some(plaza)))
            || !matches!(
                plan.strategy,
                GrandStrategy::Conquest | GrandStrategy::Recovery
            )
            || g.players[pid].faith < CHAPEL_FAITH_BANK / 2.0
            || BasicAi::plaza_building_item_for(g, pid, cid, false).as_ref() != Some(item)
        {
            return false;
        }
        let chapel = crate::name!("grand_masters_chapel");
        !g.player_city_ids(pid).into_iter().any(|other| {
            g.cities[&other].buildings.iter().any(|held| {
                *held == chapel
                    || g.rules
                        .buildings
                        .get(held)
                        .is_some_and(|spec| spec.replaces == Some(chapel))
            })
        }) && !self.faith_buys_a_soldier(g, pid)
    }

    /// `faith-bank-raises-the-chapel`: put the claim at the head of its
    /// city's queue and journal it. A no-op with the gene off.
    pub(super) fn claim_queue_for_the_chapel(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        let Some((cid, item, turns)) = self.chapel_claim(g, pid, plan) else {
            return;
        };
        let before = g.cities[&cid].queue.first().cloned();
        if g.apply(
            pid,
            &Action::Produce {
                city: cid,
                item: item.clone(),
            },
        )
        .is_err()
        {
            return;
        }
        let city = &g.cities[&cid];
        let name = |item: &Item| match item {
            Item::Building { building } => building.as_str().replace('_', " "),
            Item::Unit { unit } => unit.as_str().replace('_', " "),
            Item::District { district, .. } => district.as_str().replace('_', " "),
            Item::Wonder { wonder, .. } => wonder.as_str().replace('_', " "),
            other => format!("{other:?}"),
        };
        let displaced = before.as_ref().map_or_else(
            || "an idle queue".to_string(),
            |head| format!("{} (it keeps its progress)", name(head)),
        );
        think!(self.journal(), Economy, Decision,
               "{} raises the {} for the Faith bank", city.name, name(&item);
               "faith-bank-raises-the-chapel: {:.0} Faith banked and no soldier is on the Faith purchase list; the Grand Master's Chapel puts them there; {:.1} turns, ahead of {displaced}",
               g.players[pid].faith, turns;
               city.pos);
    }
}
