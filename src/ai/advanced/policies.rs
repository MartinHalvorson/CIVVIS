//! Policies and governors: which policy cards `AdvancedAi` slots and where
//! it sends its governors.
//!
//! `strategic_policies` reviews the cards each turn: `policies/deck.rs` says
//! which the plan wants, `policies/seats.rs` which card gives up its seat for
//! which. The card checks here say when a card pays or fits: the pantheon faith card,
//! Merchant Confederation, Urban Planning against Colonization and the
//! Builder cards, maintenance relief, loyalty, the Liberalism repair bar,
//! and whether a swap fits. `strategic_governors` appoints and promotes
//! governors (`governor_priority`, `best_governor_city`,
//! `governor_promotion_priority`).
//!
//! Moved verbatim out of the one `impl AdvancedAi` block in `advanced.rs`
//! (2026-11-05). Methods the rest of the controller calls are `pub(super)`;
//! the code is otherwise unchanged.

use super::*;
use crate::per_rules::PerRules;
use crate::shared_sort::SharedSort;
use std::rc::Rc;
use std::sync::Arc;

const SLOT_OTHER: u8 = 0;
const SLOT_MILITARY: u8 = 1;
const SLOT_ECONOMIC: u8 = 2;
const SLOT_DIPLOMATIC: u8 = 3;

/// Per-`Rules` lookup tables for `AdvancedAi::strategic_policies`, which would
/// otherwise scan all 150+ policies every turn.
struct PolicyRulesTable {
    /// Indexed by `policy_name.id()`: civic requirements (`None` = always
    /// unlocked) of successor policies that replace this card.
    replaced_by: Vec<Vec<Option<Name>>>,
    /// Non-dark-age policies granting `diplomatic_favor_per_turn > EPSILON`.
    direct_favor_policies: Box<[(Name, f64)]>,
    /// Indexed by `policy_name.id()`: `SLOT_*` code.
    slot_code: Vec<u8>,
    /// Indexed by `policy_name.id()`: era of the unlocking civic (`0` if none).
    civic_era: Vec<usize>,
    /// Indexed by `policy_name.id()`: whether the policy is a Dark Age card.
    dark_age: Vec<bool>,
}

impl PolicyRulesTable {
    fn build(rules: &crate::rules::Rules) -> Self {
        let mut max_id = 0usize;
        for (&name, spec) in &rules.policies {
            max_id = max_id.max(name.id() as usize + 1);
            for &old in &spec.replaces {
                max_id = max_id.max(old.id() as usize + 1);
            }
        }
        let mut replaced_by: Vec<Vec<Option<Name>>> = vec![Vec::new(); max_id];
        let mut direct_favor_policies: Vec<(Name, f64)> = Vec::new();
        let mut slot_code = vec![SLOT_OTHER; max_id];
        let mut civic_era = vec![0usize; max_id];
        let mut dark_age = vec![false; max_id];

        for (&name, spec) in &rules.policies {
            let id = name.id() as usize;
            slot_code[id] = match spec.slot.as_str() {
                "military" => SLOT_MILITARY,
                "economic" => SLOT_ECONOMIC,
                "diplomatic" => SLOT_DIPLOMATIC,
                _ => SLOT_OTHER,
            };
            civic_era[id] = spec
                .civic
                .as_ref()
                .and_then(|civic| rules.civics.get(civic))
                .map_or(0, |civic| civic.era);
            dark_age[id] = spec.dark_age;
            for &old in &spec.replaces {
                let old_id = old.id() as usize;
                let req = spec.civic;
                if !replaced_by[old_id].contains(&req) {
                    replaced_by[old_id].push(req);
                }
            }
            if !spec.dark_age {
                let favor = spec
                    .effects
                    .get("diplomatic_favor_per_turn")
                    .copied()
                    .unwrap_or(0.0);
                if favor.is_finite() && favor > f64::EPSILON {
                    direct_favor_policies.push((name, favor));
                }
            }
        }

        Self {
            replaced_by,
            direct_favor_policies: direct_favor_policies.into_boxed_slice(),
            slot_code,
            civic_era,
            dark_age,
        }
    }

    fn with_rules<R>(rules: &Arc<crate::rules::Rules>, f: impl FnOnce(&Self) -> R) -> R {
        thread_local! {
            static TABLES: PerRules<Rc<PolicyRulesTable>> = const { PerRules::new() };
        }
        f(&TABLES.with(|kept| kept.get(rules, |rules| Rc::new(Self::build(rules)))))
    }

    #[inline]
    fn is_obsolete(&self, card: Name, civics: &NameSet) -> bool {
        self.replaced_by
            .get(card.id() as usize)
            .is_some_and(|succs| {
                succs
                    .iter()
                    .any(|req| req.is_none_or(|civic| civics.contains(&civic)))
            })
    }

    #[inline]
    fn slot_of(&self, card: Name, rules: &crate::rules::Rules) -> u8 {
        self.slot_code
            .get(card.id() as usize)
            .copied()
            .unwrap_or_else(|| match rules.policies[card].slot.as_str() {
                "military" => SLOT_MILITARY,
                "economic" => SLOT_ECONOMIC,
                "diplomatic" => SLOT_DIPLOMATIC,
                _ => SLOT_OTHER,
            })
    }

    #[inline]
    fn era_of(&self, card: Name, rules: &crate::rules::Rules) -> usize {
        self.civic_era
            .get(card.id() as usize)
            .copied()
            .unwrap_or_else(|| {
                rules.policies[card]
                    .civic
                    .as_ref()
                    .and_then(|civic| rules.civics.get(civic))
                    .map_or(0, |civic| civic.era)
            })
    }

    #[inline]
    fn is_dark_age(&self, card: Name, rules: &crate::rules::Rules) -> bool {
        self.dark_age
            .get(card.id() as usize)
            .copied()
            .unwrap_or_else(|| rules.policies[card].dark_age)
    }
}

mod bastions;
mod deck;
#[cfg(test)]
mod fire_is_born_tests;
mod governor_placement;
#[cfg(test)]
mod league_vizier_tests;
mod legacy_seat;
mod measured;
#[path = "native_duel_limes.rs"]
mod native_duel_limes;
mod seats;
mod victor;

#[cfg(test)]
#[path = "policies/rationalism_tests.rs"]
mod rationalism_tests;

impl AdvancedAi {
    /// Whether God-King's Faith is what stands between this empire and its
    /// pantheon. See `expansion_pantheon`. True while the empire has no
    /// pantheon, holds less Faith than the pantheon costs, and would collect
    /// under `PANTHEON_FAITH_CARD_FLOOR` Faith a turn without the card — an
    /// empire with a Holy Site or a Faith wonder reaches the price on its own
    /// and keeps its slot for the plan's cards.
    pub(crate) fn pantheon_faith_card_pays(&self, g: &Game, pid: usize) -> bool {
        // One memo for the whole sweep; see `Game::query_memo`.
        let _memo = g.query_memo();
        let Some(player) = g.players.get(pid) else {
            return false;
        };
        if player.pantheon.is_some() || player.faith >= g.pantheon_faith_cost() {
            return false;
        }
        let income: f64 = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| g.city_yields(cid).faith)
            .sum::<f64>()
            + g.player_yield_extras(pid).faith;
        let card_share = if player.policies.contains(&crate::name!("god_king")) {
            g.policy_effect(pid, "capital_faith")
        } else {
            0.0
        };
        income - card_share < PANTHEON_FAITH_CARD_FLOOR
    }

    /// Whether replacing one active card with another can fit in the current
    /// typed and wildcard policy slots. This mirrors the engine's set-level
    /// seating rule before either action is applied: probing by actually
    /// unslotting a card writes a real action even when the candidate then
    /// fails and the old card is restored.
    fn policy_swap_fits(g: &Game, pid: usize, current: &Name, candidate: &str) -> bool {
        let slots = g.gov_slots(pid);
        let candidate_name = Name::new(candidate);
        PolicyRulesTable::with_rules(&g.rules, |tbl| {
            let (mut military, mut economic, mut diplomatic, mut wildcard) =
                (0i64, 0i64, 0i64, 0i64);
            let mut count = |card: Name| match tbl.slot_of(card, &g.rules) {
                SLOT_MILITARY => military += 1,
                SLOT_ECONOMIC => economic += 1,
                SLOT_DIPLOMATIC => diplomatic += 1,
                _ => wildcard += 1,
            };
            for &card in g.players[pid]
                .policies
                .iter()
                .filter(|card| *card != current)
            {
                count(card);
            }
            count(candidate_name);
            let overflow = (military - slots.military).max(0)
                + (economic - slots.economic).max(0)
                + (diplomatic - slots.diplomatic).max(0);
            overflow + wildcard <= slots.wildcard
        })
    }

    /// Whether a governed city should use the Governor-specific policy card.
    /// The host's last city may use an already free window rather than
    /// spending it on ordinary cards while the observed revolt would end the
    /// game.
    pub(super) fn loyalty_policy_needed(&self, g: &Game, pid: usize) -> bool {
        if g.host_policy_change_window(pid) != Some(true) {
            return false;
        }
        let cities = g.player_city_ids(pid);
        let [cid] = cities.as_slice() else {
            return false;
        };
        let city = &g.cities[cid];
        g.host_observed.contains(&city.pos)
            && city.loyalty.is_finite()
            && city.loyalty > 0.0
            && g.observed_city_loyalty_per_turn
                .get(cid)
                .is_some_and(|&rate| {
                    rate.is_finite()
                        && rate < 0.0
                        && city.loyalty / -rate <= LOYALTY_POLICY_TRIGGER_TURNS
                })
            && g.governor_effect(pid, *cid, "loyalty") > 0.0
    }

    /// Reassess policy cards as the civic tree advances instead of treating
    /// the first cards which filled a government as permanent.  Each plan has
    /// a complete late-game portfolio, while temporary Dark Age cards are
    /// admitted only when their explicit downside is safe for the live empire.
    /// Typed cards preferentially replace cards of their own type so wildcard
    /// capacity remains useful.
    /// `merchant-confederation-earns-its-slot`: our placed Envoys and the Gold
    /// a turn Merchant Confederation pays for them, when the card is held or
    /// available, the government has a diplomatic slot, and the Gold reaches
    /// [`MERCHANT_CONFEDERATION_GOLD_FLOOR`]. None with the gene off.
    ///
    /// The static portfolios never name the card outside Diplomacy, so a
    /// Conquest deck left it to the base deck, which scored it 0.0 (see
    /// `empire_reading`), and once the plan's own diplomatic cards unlocked
    /// they evicted anything else. Live Emperor civvis-20261014T083713Z:
    /// available from t100, never slotted, 41 Envoys at t150 and 63 at t205
    /// while income ran -11 to -48 a turn, the slot holding Charismatic
    /// Leader and then Gunboat Diplomacy.
    pub(super) fn merchant_confederation_pays(&self, g: &Game, pid: usize) -> Option<(i64, f64)> {
        if !self.merchant_confederation_earns_its_slot
            && !self.merchant_confederation_earns_its_slot_2
        {
            return None;
        }
        let card = crate::name!("merchant_confederation");
        let spec = g.rules.policies.get(&card)?;
        let held = g.players[pid].policies.contains(&card);
        if !held && !g.policy_available(pid, card) {
            return None;
        }
        if g.gov_slots(pid).diplomatic < 1 {
            return None;
        }
        let per_envoy = spec.effects.get("gold_per_envoy").copied().unwrap_or(0.0);
        let envoys: i64 = g.players[pid].envoys.iter().map(|(_, count)| *count).sum();
        let gold = per_envoy * envoys as f64;
        (gold >= MERCHANT_CONFEDERATION_GOLD_FLOOR).then_some((envoys, gold))
    }

    /// Whether the deck holds a maintenance-relief card (Conscription,
    /// Levée en Masse). With `policy-deck-hysteresis` the deck the turn began
    /// with counts too. The base governor's `revise_policy_deck` runs first
    /// in the turn and may unslot the card, and the relief then read as
    /// already gone. The emergency dropped it while the Gold still covered
    /// the bill, and the host charged the full bill next turn. Live King
    /// 2026-10-03T040354Z t206: Levée left the deck at 33 Gold and +2.9 a
    /// turn, the bill rose from 206 to 272, and the treasury hit zero.
    pub(super) fn maintenance_relief_held(&self, g: &Game, pid: usize) -> bool {
        let relief = |deck: &NameSet| {
            deck.iter()
                .any(|card| matches!(card.as_str(), "conscription" | "levee_en_masse"))
        };
        relief(&g.players[pid].policies)
            || ((self.policy_deck_hysteresis || self.policy_deck_hysteresis_2)
                && relief(&self.turn_start_policies))
    }

    /// Whether a held maintenance relief still pays for itself: with
    /// `policy-deck-hysteresis-2`, the maintenance emergency outlasts a
    /// treasury over the reserve while the income is below the discount the
    /// card gives (1 Gold per military unit, Conscription's; Levée's is 2).
    /// Live King 2026-10-03T081800Z t205: a mid-turn windfall took the
    /// treasury from 250 to 485, over the 300 reserve, so the emergency ended
    /// and Conscription, which no base conquest list names, was the first card
    /// evicted. Income went from +14 to -15 and the unit bill from 104 to 133;
    /// the treasury was empty at t211 and the army disbanded from 34 units to
    /// 7 by t234.
    pub(super) fn relief_outruns_income(&self, g: &Game, pid: usize, military: usize) -> bool {
        self.policy_deck_hysteresis_2
            && self.maintenance_relief_held(g, pid)
            && g.players[pid].gold_per_turn < military as f64
    }

    /// The Amenity surplus under which a two-district city calls for
    /// Liberalism. Liberalism is +1 Amenity in exactly those cities, so once
    /// it is slotted a city that sits at 0 needs it to stay content. Without
    /// `policy-deck-hysteresis` the rule asked only while a deficit showed.
    /// It then swapped Liberalism out the turn after it had repaired the
    /// deficit, and back in a turn later: live King 2026-10-03T040354Z
    /// alternated Aesthetics and Liberalism every turn from 110 to 132.
    pub(super) fn liberalism_repair_bar(&self, g: &Game, pid: usize) -> i64 {
        if (self.policy_deck_hysteresis || self.policy_deck_hysteresis_2)
            && g.players[pid]
                .policies
                .contains(&crate::name!("liberalism"))
        {
            1
        } else {
            0
        }
    }

    /// See `colonization_earns_its_slot`: whether Urban Planning, available
    /// to this empire, adds more production than Colonization's +50% adds to
    /// the cities whose queue opens with a Settler.
    fn urban_planning_outearns_colonization(g: &Game, pid: usize, city_ids: &[u32]) -> bool {
        // One memo for the whole sweep; see `Game::query_memo`.
        let _memo = g.query_memo();
        let planning = Name::new("urban_planning");
        let colonization = Name::new("colonization");
        if !g.policy_available(pid, planning) && !g.players[pid].policies.contains(&planning) {
            return false;
        }
        let pct = |card: &Name, effect: &str| {
            g.rules
                .policies
                .get(card)
                .and_then(|spec| spec.effects.get(effect).copied())
                .unwrap_or(0.0)
        };
        let settler_gain: f64 = city_ids
            .iter()
            .filter(|city| {
                matches!(
                    g.cities[city].queue.first(),
                    Some(Item::Unit { unit }) if unit == "settler"
                )
            })
            .map(|city| {
                g.city_yields(*city).production * pct(&colonization, "settler_production_pct")
                    / 100.0
            })
            .sum();
        let planning_gain = pct(&planning, "city_production") * city_ids.len() as f64;
        planning_gain > settler_gain
    }

    /// See `colonization_earns_its_slot_2`: whether Urban Planning, available
    /// to this empire, adds more production than Ilkum's +30% adds to the
    /// cities whose queue opens with a Builder, while no card adding build
    /// charges (Serfdom, Public Works) is on the menu or slotted.
    fn urban_planning_outearns_builder_cards(g: &Game, pid: usize, city_ids: &[u32]) -> bool {
        // One memo for the whole sweep; see `Game::query_memo`.
        let _memo = g.query_memo();
        let planning = Name::new("urban_planning");
        let held_or_offered =
            |card: &Name| g.players[pid].policies.contains(card) || g.policy_available(pid, *card);
        if !held_or_offered(&planning)
            || ["serfdom", "public_works"]
                .iter()
                .any(|card| held_or_offered(&Name::new(card)))
        {
            return false;
        }
        let pct = |card: &str, effect: &str| {
            g.rules
                .policies
                .get(&Name::new(card))
                .and_then(|spec| spec.effects.get(effect).copied())
                .unwrap_or(0.0)
        };
        let ilkum_gain: f64 = city_ids
            .iter()
            .filter(|city| {
                matches!(
                    g.cities[city].queue.first(),
                    Some(Item::Unit { unit }) if unit == "builder"
                )
            })
            .map(|city| {
                g.city_yields(*city).production * pct("ilkum", "builder_production_pct") / 100.0
            })
            .sum();
        pct("urban_planning", "city_production") * city_ids.len() as f64 > ilkum_gain
    }

    /// In 6P (or any non-duel) games with `walls-for-the-war-front` armed,
    /// slot Limes (+100% defensive buildings) when at war with a major or
    /// facing a live border/capital wall threat and at least one city is
    /// building walls (or about to start them on the war front this turn).
    pub(super) fn wartime_limes_window(
        &self,
        g: &Game,
        pid: usize,
        at_major_war: bool,
    ) -> Option<usize> {
        if !self.walls_for_the_war_front {
            return None;
        }
        let limes = crate::name!("limes");
        let held = g.players[pid].policies.contains(&limes);
        if !held && !g.policy_available(pid, limes) {
            return None;
        }
        if !g.host_observed.is_empty() && g.host_policy_change_window(pid) != Some(true) {
            return None;
        }
        // Only activate for a real major-civ war or a stronger major neighbor
        // massing at our capital; peacetime barbarian raids must not evict
        // Discipline (+5 CS vs barbarians) for Limes.
        let under_threat = at_major_war || self.capital_walls_research_threat(g, pid).is_some();
        if !under_threat {
            return None;
        }
        let walls_item = Item::Building {
            building: crate::name!("walls"),
        };
        let wall_cities = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|&cid| {
                let city = &g.cities[&cid];
                let queued_wall = city.queue.first().is_some_and(|item| {
                    matches!(
                        item,
                        Item::Building { building }
                            if g.rules.is_wall(*building)
                    ) && (held || {
                        let prod = g.city_yields(cid).production.max(0.1);
                        let rem = g.item_remaining_cost_for_city(pid, cid, item);
                        rem > prod + f64::EPSILON
                    })
                });
                let pending_war_front_wall = at_major_war
                    && self.war_front_walls_threat(g, pid, cid).is_some()
                    && g.can_produce(pid, cid, &walls_item);
                queued_wall || pending_war_front_wall
            })
            .count();
        (wall_cities > 0).then_some(wall_cities)
    }

    /// Military cards 6P wartime Limes may displace: routine combat/filler
    /// military cards, or unit-production cards whose boosted queue output is
    /// smaller than Limes's +100% wall production boost. Never displaces
    /// upkeep relief, loyalty, upgrade discounts, Bastions, or Retainers.
    pub(super) fn wartime_limes_can_replace(
        g: &Game,
        pid: usize,
        card: &Name,
        at_major_war: bool,
    ) -> bool {
        if g.rules.policies[card].slot != "military" {
            return false;
        }
        match card.as_str() {
            "discipline" => at_major_war || g.barb_pid.is_none(),
            "survey"
            | "strategos"
            | "logistics"
            | "raid"
            | "total_war"
            | "military_research"
            | "press_gangs"
            | "after_action_reports"
            | "wars_of_religion" => true,
            "agoge" | "feudal_contract" | "grande_armee" | "modern_drill" | "military_first"
            | "maneuver" | "chivalry" => {
                let is_cav_card = matches!(card.as_str(), "maneuver" | "chivalry");
                let mut wall_gain = 0.0;
                let mut unit_gain = 0.0;
                for cid in g.player_city_ids(pid) {
                    let prod = g.city_yields(cid).production;
                    match g.cities[&cid].queue.first() {
                        Some(Item::Building { building }) if g.rules.is_wall(*building) => {
                            wall_gain += prod;
                        }
                        Some(Item::Unit { unit }) => {
                            if let Some(spec) = g.rules.units.get(unit) {
                                let matches_card = if is_cav_card {
                                    spec.cavalry
                                } else {
                                    spec.class == "military"
                                        && !spec.cavalry
                                        && matches!(spec.domain.as_deref(), None | Some("land"))
                                };
                                if matches_card {
                                    unit_gain += prod * 0.5;
                                }
                            }
                        }
                        _ => {}
                    }
                }
                wall_gain >= unit_gain
            }
            _ => false,
        }
    }

    /// Under BBG, Moksha owns Connoisseur (+1 Culture/citizen), +15% Culture,
    /// and Curator (+100% Great Work Tourism); Pingala is Science-only.
    pub(super) fn curator_governor(g: &Game) -> &'static str {
        if g.base_ruleset.uses_bbg() {
            "moksha"
        } else {
            "pingala"
        }
    }

    pub(super) fn governor_priority(g: &Game, strategy: GrandStrategy) -> &'static [&'static str] {
        if g.base_ruleset.uses_bbg() {
            return match strategy {
                GrandStrategy::Expansion => &[
                    "magnus", "pingala", "moksha", "liang", "reyna", "victor", "amani",
                ],
                GrandStrategy::Science => &[
                    "pingala", "magnus", "moksha", "reyna", "liang", "victor", "amani",
                ],
                GrandStrategy::Culture => &[
                    "moksha", "pingala", "reyna", "magnus", "liang", "victor", "amani",
                ],
                GrandStrategy::Religion => &[
                    "moksha", "magnus", "pingala", "amani", "liang", "victor", "reyna",
                ],
                GrandStrategy::Diplomacy => {
                    if g.players.iter().any(|p| p.alive && p.is_city_state()) {
                        &[
                            "amani", "moksha", "pingala", "reyna", "magnus", "liang", "victor",
                        ]
                    } else {
                        &[
                            "moksha", "pingala", "reyna", "magnus", "liang", "victor", "amani",
                        ]
                    }
                }
                GrandStrategy::Conquest => &[
                    "victor", "magnus", "pingala", "liang", "reyna", "moksha", "amani",
                ],
                GrandStrategy::Recovery => &[
                    "victor", "reyna", "magnus", "pingala", "moksha", "liang", "amani",
                ],
            };
        }
        match strategy {
            GrandStrategy::Expansion => &[
                "magnus", "pingala", "liang", "reyna", "victor", "moksha", "amani",
            ],
            GrandStrategy::Science => &[
                "pingala", "magnus", "reyna", "liang", "victor", "moksha", "amani",
            ],
            GrandStrategy::Culture => &[
                "pingala", "reyna", "liang", "magnus", "moksha", "victor", "amani",
            ],
            GrandStrategy::Religion => &[
                "moksha", "pingala", "magnus", "amani", "liang", "victor", "reyna",
            ],
            GrandStrategy::Diplomacy => {
                if g.players.iter().any(|p| p.alive && p.is_city_state()) {
                    &[
                        "amani", "pingala", "reyna", "magnus", "liang", "victor", "moksha",
                    ]
                } else {
                    &[
                        "pingala", "reyna", "magnus", "liang", "victor", "moksha", "amani",
                    ]
                }
            }
            GrandStrategy::Conquest => &[
                "victor", "magnus", "pingala", "liang", "reyna", "moksha", "amani",
            ],
            GrandStrategy::Recovery => &[
                "victor", "reyna", "magnus", "pingala", "liang", "moksha", "amani",
            ],
        }
    }

    /// Whether Pingala's first titles pay by the citizen. Rise and Fall's only hurry the
    /// buildings of one kind of district.
    pub(super) fn pingala_pays_by_citizen(g: &Game) -> bool {
        let pingala = g.rules.governors.get("pingala");
        let title = pingala.and_then(|spec| spec.promotions.get("connoisseur"));
        title.is_some_and(|title| title.effects.contains_key("culture_per_pop"))
    }

    /// The titles of each Governor, the wanted one first. Those of Rise and Fall stand
    /// among Gathering Storm's: only what the rules of the game have is ever offered.
    fn governor_promotion_priority(
        &self,
        g: &Game,
        strategy: GrandStrategy,
        governor: &str,
    ) -> &'static [&'static str] {
        let planning = self.plays_planning_rules();
        match governor {
            // BBG keeps the Firaxis identifiers and changes their benefits.
            // Industrialist spares the population spent on a Settler.
            // Tier-3 `vertical_integration` requires `surplus_logistics` OR
            // `black_marketeer`, so taking it right after `surplus_logistics`
            // unlocks multi-IZ stacking one title earlier.
            "magnus" if g.base_ruleset.uses_bbg() && planning => &[
                "industrialist",
                "provision",
                "surplus_logistics",
                "vertical_integration",
                "black_marketeer",
            ],
            "magnus" if g.base_ruleset.uses_bbg() => &[
                "industrialist",
                "provision",
                "surplus_logistics",
                "black_marketeer",
                "vertical_integration",
            ],
            // Under BBG, `space_initiative` (+30% Space Race Production)
            // requires `campus_buildings` OR `domestic_trade`. Taking it right
            // after `campus_buildings` unlocks the launch multiplier one full
            // Governor Title earlier.
            "pingala" if g.base_ruleset.uses_bbg() && planning => &[
                "researcher",
                "grants",
                "campus_buildings",
                "space_initiative",
                "domestic_trade",
            ],
            "pingala" if g.base_ruleset.uses_bbg() => &[
                "researcher",
                "grants",
                "campus_buildings",
                "domestic_trade",
                "space_initiative",
            ],
            // Either of the first two opens the way to Grants; the other can wait.
            "pingala" if !Self::pingala_pays_by_citizen(g) => {
                if strategy == GrandStrategy::Culture {
                    &[
                        "connoisseur",
                        "grants",
                        "researcher",
                        "space_initiative",
                        "arms_race_proponent",
                    ]
                } else {
                    &[
                        "researcher",
                        "grants",
                        "space_initiative",
                        "connoisseur",
                        "arms_race_proponent",
                    ]
                }
            }
            "pingala" if strategy == GrandStrategy::Culture => &[
                "connoisseur",
                "researcher",
                "grants",
                "curator",
                "space_initiative",
            ],
            "pingala" => &[
                "researcher",
                "connoisseur",
                "grants",
                "space_initiative",
                "curator",
            ],
            "magnus" => &[
                "provision",
                "surplus_logistics",
                "black_marketeer",
                "industrialist",
                "vertical_integration",
            ],
            // Under BBG, Culture seats benefit strongly from City Parks
            // (`+3 Sci, +2 Cul, +1 Amenity, +2 Housing, +2 adj Appeal` for
            // National Parks & Resorts) while still reaching Tier-3
            // `water_works` in three titles via `parks_and_recreation`.
            "liang"
                if g.base_ruleset.uses_bbg() && planning && strategy == GrandStrategy::Culture =>
            {
                &[
                    "reinforced_materials",
                    "parks_and_recreation",
                    "water_works",
                    "agriculture",
                    "zoning_commissioner",
                ]
            }
            // Under BBG, `water_works` (+1 Amenity & +1 Housing per District)
            // requires `zoning_commissioner` OR `parks_and_recreation`. Taking
            // `agriculture -> zoning_commissioner -> water_works` reaches
            // Tier 3 in three titles instead of four.
            "liang" if g.base_ruleset.uses_bbg() && planning => &[
                "agriculture",
                "zoning_commissioner",
                "water_works",
                "reinforced_materials",
                "parks_and_recreation",
            ],
            "liang" if g.base_ruleset.uses_bbg() => &[
                "agriculture",
                "reinforced_materials",
                "zoning_commissioner",
                "water_works",
                "parks_and_recreation",
            ],
            "liang" => &[
                "infrastructure",
                "zoning_commissioner",
                "aquaculture",
                "reinforced_materials",
                "water_works",
                "architect",
                "parks_and_recreation",
            ],
            "reyna" => &[
                "harbormaster",
                "forestry_management",
                "tax_collector",
                "contractor",
                "renewable_subsidizer",
                "curator",
                "foreign_exchange",
            ],
            // Under BBG, the training route saves resources and grants
            // a promotion. The garrison route gives the extra city strike.
            "victor" if g.base_ruleset.uses_bbg() && strategy == GrandStrategy::Conquest => &[
                "defense_logistics",
                "arms_race_proponent",
                "garrison_commander",
                "embrasure",
                "air_defense_initiative",
            ],
            "victor" if g.base_ruleset.uses_bbg() => &[
                "garrison_commander",
                "embrasure",
                "defense_logistics",
                "arms_race_proponent",
                "air_defense_initiative",
            ],
            "victor" => &[
                "garrison_commander",
                "defense_logistics",
                "embrasure",
                "security_expert",
                "air_defense_initiative",
                "arms_race_proponent",
            ],
            "moksha" if g.base_ruleset.uses_bbg() && strategy == GrandStrategy::Culture => &[
                "connoisseur",
                "divine_architect",
                "curator",
                "citadel_of_god",
                "patron_saint",
            ],
            "moksha" if g.base_ruleset.uses_bbg() && strategy == GrandStrategy::Religion => &[
                "citadel_of_god",
                "patron_saint",
                "connoisseur",
                "divine_architect",
                "curator",
            ],
            "moksha" if g.base_ruleset.uses_bbg() => &[
                "connoisseur",
                "divine_architect",
                "citadel_of_god",
                "patron_saint",
                "curator",
            ],
            "moksha" => &[
                "grand_inquisitor",
                "laying_on_of_hands",
                "citadel_of_god",
                "patron_saint",
                "divine_architect",
            ],
            "ibrahim" if g.base_ruleset.uses_bbg() && strategy == GrandStrategy::Conquest => &[
                "serasker",
                "capou_agha",
                "grand_vizier",
                "head_falconer",
                "khass_oda_bashi",
            ],
            "ibrahim" if g.base_ruleset.uses_bbg() => &[
                "head_falconer",
                "khass_oda_bashi",
                "grand_vizier",
                "serasker",
                "capou_agha",
            ],
            "fire_is_born" => &[
                "waka_outpost",
                "peten_expedition",
                "fall_of_jaguar_paw",
                "assault_on_uaxactun",
                "overseer_of_kings",
            ],
            "amani" if g.base_ruleset.uses_bbg() => &[
                "affluence",
                "foreign_investor",
                "puppeteer",
                "negotiator",
                "local_informants",
            ],
            "amani" => &[
                "emissary",
                "affluence",
                "local_informants",
                "foreign_investor",
                "puppeteer",
                "prestige",
                "promoter",
            ],
            _ => &[],
        }
    }

    fn best_governor_city(
        &self,
        g: &Game,
        pid: usize,
        governor: &str,
        plan: &StrategicPlan,
    ) -> Option<u32> {
        let occupied: BTreeSet<u32> = g.players[pid]
            .governor_roster
            .values()
            .filter_map(|state| state.city)
            .collect();
        let mut candidates: Vec<u32> = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|city| !occupied.contains(city))
            .collect();
        if matches!(governor, "amani" | "fire_is_born") {
            // The city-states they know, have seen and are at peace with.
            candidates.extend(
                g.players
                    .iter()
                    .filter(|player| player.alive && player.is_city_state())
                    .flat_map(|player| g.player_city_ids(player.id))
                    .filter(|city| !occupied.contains(city))
                    .filter(|city| g.may_post_governor(pid, Name::new(governor), *city)),
            );
        }
        // `max_by` re-evaluates both sides of every comparison, so each city's
        // yields would otherwise be recomputed a logarithmic number of times.
        let _memo = g.query_memo();
        let victor_vision =
            (governor == "victor" && self.plays_planning_rules() && g.at_war_with_a_major(pid))
                .then(|| g.player_vision_frame(pid));
        let gov_promos = g.players[pid]
            .governor_roster
            .get(governor)
            .map(|state| &state.promotions);
        let has_curator = gov_promos.is_some_and(|p| p.contains("curator"));
        let has_vi = gov_promos.is_some_and(|p| p.contains("vertical_integration"));
        let has_puppeteer = gov_promos.is_some_and(|p| p.contains("puppeteer"));
        let curator_gov = Self::curator_governor(g);
        let housed_works = (self.governor_payoff_placement_on() && governor == curator_gov)
            .then(|| g.housed_great_works(pid));
        candidates.into_iter().max_by(|left, right| {
            let value = |city_id: u32| {
                let city = &g.cities[&city_id];
                let yields = g.city_yields(city_id);
                let own = city.owner == pid;
                let commercial = city.districts.keys().any(|district| {
                    matches!(
                        g.district_family(*district).as_str(),
                        "commercial_hub" | "harbor"
                    )
                }) as i32 as f64;
                let holy = city
                    .districts
                    .keys()
                    .any(|district| g.district_family(*district) == "holy_site")
                    as i32 as f64;
                let base = if own {
                    (100.0 - city.loyalty).max(0.0) * 2.0
                } else {
                    0.0
                };
                base + self.conversion_hold_governor_bonus(g, pid, city_id, governor)
                    + match governor {
                        "pingala" if g.base_ruleset.uses_bbg() => {
                            city.pop as f64 * 14.0
                                + yields.science * 12.0
                                + self.science_drive_governor_bonus(g, governor, city_id)
                        }
                        "pingala" => {
                            city.pop as f64 * 14.0
                                + yields.science * 9.0
                                + yields.culture * 9.0
                                + self.science_drive_governor_bonus(g, governor, city_id)
                                + self.pingala_curator_placement_bonus(
                                    g,
                                    housed_works.as_deref(),
                                    city_id,
                                    has_curator,
                                    plan.strategy,
                                )
                        }
                        "magnus" => {
                            city.pop as f64 * 5.0
                                + yields.food * 5.0
                                + yields.production * 11.0
                                + matches!(
                                    city.queue.first(),
                                    Some(Item::Unit { unit }) if unit == "settler"
                                ) as i32 as f64
                                    * 180.0
                                + self.magnus_vertical_integration_bonus(g, pid, city_id, has_vi)
                                + self.magnus_chop_governor_bonus(g, pid, city_id, governor, plan)
                        }
                        "ibrahim" => yields.production * 10.0 + city.pop as f64 * 8.0,
                        "liang" => yields.production * 10.0 + city.owned_tiles.len() as f64 * 2.0,
                        "reyna" => city.pop as f64 * 8.0 + yields.gold * 13.0 + commercial * 150.0,
                        "victor" => {
                            let hostiles = victor_vision.as_ref().map_or(0, |vision| {
                                Self::victor_city_hostiles(g, pid, city_id, vision)
                            });
                            let attacked = if self.plays_planning_rules()
                                && city.last_attacked > 0
                                && g.turn.saturating_sub(city.last_attacked) <= 4
                            {
                                400.0
                            } else {
                                0.0
                            };
                            plan.threatened_city.is_some_and(|target| target == city_id) as i32
                                as f64
                                * 600.0
                                + attacked
                                + hostiles as f64 * 150.0
                                + city.wall_hp.max(0) as f64
                                + city.pop as f64 * 5.0
                        }
                        "moksha" if g.base_ruleset.uses_bbg() => {
                            let curator_bonus = self.pingala_curator_placement_bonus(
                                g,
                                housed_works.as_deref(),
                                city_id,
                                has_curator,
                                plan.strategy,
                            );
                            if plan.strategy == GrandStrategy::Religion {
                                yields.faith * 14.0
                                    + holy * 180.0
                                    + (g.players[pid].holy_city == Some(city_id)) as i32 as f64
                                        * 220.0
                                    + city.pop as f64 * 6.0
                                    + yields.culture * 4.0
                                    + curator_bonus
                            } else {
                                city.pop as f64 * 14.0
                                    + yields.culture * 12.0
                                    + yields.faith * 4.0
                                    + curator_bonus
                            }
                        }
                        "moksha" => {
                            yields.faith * 14.0
                                + holy * 180.0
                                + (g.players[pid].holy_city == Some(city_id)) as i32 as f64 * 220.0
                        }
                        "amani" | "fire_is_born" if !own => self.amani_city_state_placement_score(
                            g,
                            pid,
                            city.owner,
                            has_puppeteer,
                            plan.strategy,
                        ),
                        "amani" | "fire_is_born" => (100.0 - city.loyalty).max(0.0) * 5.0,
                        _ => 0.0,
                    }
            };
            value(*left)
                .partial_cmp(&value(*right))
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| right.cmp(left))
        })
    }

    pub(super) fn preferred_governor_promotion(
        &self,
        g: &Game,
        pid: usize,
        strategy: GrandStrategy,
        governor: &str,
    ) -> Option<String> {
        let available = g.available_governor_promotions(pid, governor);
        // EXPERIMENT: the league's players send every Trader to Pingala's city, where each
        // route then brings 3 Science and 1 Food more. The title for it also opens the way
        // to the Space Initiative, one title sooner than the Campus buildings do.
        if governor == "pingala"
            && g.base_ruleset.uses_bbg()
            && g.players[pid].counters.contains_key("exp_hub")
        {
            let racing = g.players[pid].techs.contains(&crate::name!("rocketry"));
            let order = if racing {
                ["researcher", "domestic_trade", "space_initiative", "grants"]
            } else {
                ["researcher", "domestic_trade", "grants", "campus_buildings"]
            };
            let wanted = order
                .iter()
                .find(|title| available.iter().any(|a| a == *title));
            if let Some(title) = wanted {
                return Some((*title).to_string());
            }
        }
        let strategy = self.pingala_title_strategy(g, strategy, governor);
        self.governor_promotion_priority(g, strategy, governor)
            .iter()
            .find(|promotion| available.iter().any(|candidate| candidate == **promotion))
            .map(|promotion| (*promotion).to_string())
    }

    /// Visible non-embarked hostile major military units within 4 tiles of `cid`.
    fn victor_city_hostiles(
        g: &Game,
        pid: usize,
        cid: u32,
        vision: &crate::world::TileBits,
    ) -> usize {
        let Some(city) = g.cities.get(&cid) else {
            return 0;
        };
        g.units
            .values()
            .filter(|u| {
                u.owner != pid
                    && g.players[u.owner].alive
                    && g.players[u.owner].is_major()
                    && g.is_at_war(pid, u.owner)
                    && g.wdist_capped(city.pos, u.pos, 4) <= 4
                    && g.sees(vision, u.pos)
                    && g.unit_visible_to(u.id, pid)
                    && !g.is_embarked(u)
                    && g.rules.units[u.kind].class == "military"
            })
            .count()
    }

    pub(super) fn strategic_governors(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        let strategy = self.governor_title_strategy(g, pid, plan.strategy);
        let large_nobarb_bbg =
            g.base_ruleset.uses_bbg() && self.large_no_barbarians_planning_game(g);
        let base_priority = if large_nobarb_bbg && strategy == GrandStrategy::Conquest {
            // Under BBG, keep Pingala -> Magnus -> Moksha on Science so
            // Magnus's early chops and Surplus Logistics are not delayed, while
            // moving Moksha up to 4th on Conquest and letting Connoisseur alone
            // complete Moksha's foundation below.
            &[
                "victor", "magnus", "pingala", "moksha", "liang", "reyna", "amani",
            ][..]
        } else {
            Self::governor_priority(g, strategy)
        };
        let mut priority = std::borrow::Cow::Borrowed(base_priority);
        if g.base_ruleset.uses_bbg() && g.may_have_governor(pid, crate::name!("ibrahim")) {
            // Suleiman can combine Pasha's military production with
            // Serasker and Capou Agha in the first three titles.
            let slot = usize::from(strategy != GrandStrategy::Conquest);
            priority.to_mut().insert(slot, "ibrahim");
        }
        if g.base_ruleset == crate::setup::BaseRuleset::CplPractice
            && g.may_have_governor(pid, crate::name!("fire_is_born"))
        {
            // Both Governors bring two Envoys. Prefer the one who can
            // establish in three turns, keeping both posts available.
            if let Some(slot) = priority.iter().position(|&name| name == "amani") {
                priority.to_mut().insert(slot, "fire_is_born");
            }
        }
        while g.governor_titles_available(pid) > 0 {
            // EXPERIMENT: spread the titles by coin. See `game/exp_gifts.rs`.
            let roster = &g.players[pid].governor_roster;
            if g.players[pid].counters.contains_key("exp_spread")
                && roster.values().any(|state| !state.promotions.is_empty())
                && roster.len() < g.player_city_ids(pid).len()
            {
                let next = priority.iter().find_map(|governor| {
                    (!roster.contains_key(governor))
                        .then(|| self.best_governor_city(g, pid, governor, plan))
                        .flatten()
                        .filter(|city| g.cities[city].owner == pid)
                        .map(|city| (Name::new(governor), city))
                });
                if let Some((governor, city)) = next {
                    let post = Action::AppointGovernor { governor, city };
                    if g.apply(pid, &post).is_ok() {
                        continue;
                    }
                }
            }
            // Strategy can change every assessment window, but Governor
            // Titles arrive much more slowly. Finish the earliest incumbent's
            // two-promotion foundation before adapting the roster, otherwise
            // transient wars or victory races recreate the old dilution bug.
            let primary_name = g.players[pid]
                .governor_roster
                .iter()
                // `domination-seat-appoints-pingala-first`: Researcher
                // completes Pingala's foundation on a Domination seat.
                // Under BBG on large No-Barbarians boards, Connoisseur alone
                // completes Moksha's foundation for non-Culture/non-Religion
                // seats so Magnus still arrives immediately as the 3rd anchor.
                .filter(|(name, state)| {
                    let bbg_moksha_connoisseur_done = large_nobarb_bbg
                        && name.as_str() == "moksha"
                        && !matches!(strategy, GrandStrategy::Culture | GrandStrategy::Religion)
                        && state.promotions.contains("connoisseur");
                    state.promotions.len() < 2
                        && !bbg_moksha_connoisseur_done
                        && !self.domination_pingala_founded(g, pid, name.as_str(), plan.strategy)
                })
                .min_by_key(|(name, state)| (state.assigned_turn, name.as_str()))
                .map(|(name, _)| *name)
                .unwrap_or_else(|| Name::new(priority[0]));
            let primary = primary_name.as_str();
            if !g.players[pid].governor_roster.contains_key(primary) {
                if let Some(city) = self.best_governor_city(g, pid, primary, plan) {
                    if g.apply(
                        pid,
                        &Action::AppointGovernor {
                            governor: Name::new(primary),
                            city,
                        },
                    )
                    .is_ok()
                    {
                        continue;
                    }
                }
            }

            let primary_promotions = g.players[pid]
                .governor_roster
                .get(primary)
                .map(|state| state.promotions.len())
                .unwrap_or(0);
            let moksha_foundation_done = large_nobarb_bbg
                && primary == "moksha"
                && !matches!(strategy, GrandStrategy::Culture | GrandStrategy::Religion)
                && g.players[pid]
                    .governor_roster
                    .get("moksha")
                    .is_some_and(|state| state.promotions.contains("connoisseur"));
            if primary_promotions < 2 && !moksha_foundation_done {
                if let Some(promotion) =
                    self.governor_promotion_for_board(g, pid, strategy, primary)
                {
                    if g.apply(
                        pid,
                        &Action::PromoteGovernor {
                            governor: Name::new(primary),
                            promotion: Name::new(&promotion),
                        },
                    )
                    .is_ok()
                    {
                        // `domination-seat-raises-its-culture`: journal the
                        // Connoisseur it brought forward.
                        self.explain_domination_connoisseur(g, pid, primary, &promotion);
                        continue;
                    }
                }
            }

            // After both tier-one promotions are online, establish one
            // complementary governor before completing the primary's tree.
            if g.players[pid].governor_roster.len() < 2 {
                if let Some((governor, city)) = priority.iter().skip(1).find_map(|governor| {
                    (!g.players[pid].governor_roster.contains_key(governor))
                        .then(|| {
                            self.best_governor_city(g, pid, governor, plan)
                                .map(|city| ((*governor).to_string(), city))
                        })
                        .flatten()
                }) {
                    if g.apply(
                        pid,
                        &Action::AppointGovernor {
                            governor: Name::new(&governor),
                            city,
                        },
                    )
                    .is_ok()
                    {
                        continue;
                    }
                }
            }

            // Under BBG, Pingala carries Science only while Moksha owns +15%
            // Culture and Connoisseur (+1 Culture/pop). Once our first two
            // governors have their 2-promotion foundations, appoint the 3rd
            // regional anchor (Moksha on Science/Expansion/Conquest, Reyna on
            // Culture) before finishing the primary's remaining tree — except
            // when a victory closer (`space_initiative` after Rocketry or
            // Culture `curator`) is ready on the primary.
            let bbg_third_anchor_first = g.base_ruleset.uses_bbg()
                && self.plays_planning_rules()
                && g.players[pid].governor_roster.len() < 3
                && !(primary == "pingala"
                    && g.players[pid].techs.contains(&crate::name!("rocketry")))
                && !(primary == "moksha" && strategy == GrandStrategy::Culture);
            if !bbg_third_anchor_first {
                if let Some(promotion) =
                    self.governor_promotion_for_board(g, pid, strategy, primary)
                {
                    if g.apply(
                        pid,
                        &Action::PromoteGovernor {
                            governor: Name::new(primary),
                            promotion: Name::new(&promotion),
                        },
                    )
                    .is_ok()
                    {
                        continue;
                    }
                }
            }

            // Add a third regional anchor before investing deeply in the
            // complementary governor. Further titles finish existing trees;
            // only then does the roster widen again.
            if g.players[pid].governor_roster.len() < 3 {
                if let Some((governor, city)) = priority.iter().skip(1).find_map(|governor| {
                    (!g.players[pid].governor_roster.contains_key(governor))
                        .then(|| {
                            self.best_governor_city(g, pid, governor, plan)
                                .map(|city| ((*governor).to_string(), city))
                        })
                        .flatten()
                }) {
                    if g.apply(
                        pid,
                        &Action::AppointGovernor {
                            governor: Name::new(&governor),
                            city,
                        },
                    )
                    .is_ok()
                    {
                        continue;
                    }
                }
            }

            if bbg_third_anchor_first {
                if let Some(promotion) =
                    self.governor_promotion_for_board(g, pid, strategy, primary)
                {
                    if g.apply(
                        pid,
                        &Action::PromoteGovernor {
                            governor: Name::new(primary),
                            promotion: Name::new(&promotion),
                        },
                    )
                    .is_ok()
                    {
                        continue;
                    }
                }
            }

            let next_promotion = priority.iter().find_map(|governor| {
                self.governor_promotion_for_board(g, pid, strategy, governor)
                    .map(|promotion| ((*governor).to_string(), promotion))
            });
            if let Some((governor, promotion)) = next_promotion {
                if g.apply(
                    pid,
                    &Action::PromoteGovernor {
                        governor: Name::new(&governor),
                        promotion: Name::new(&promotion),
                    },
                )
                .is_ok()
                {
                    continue;
                }
            }

            let appointment = priority.iter().find_map(|governor| {
                (!g.players[pid].governor_roster.contains_key(governor))
                    .then(|| {
                        self.best_governor_city(g, pid, governor, plan)
                            .map(|city| ((*governor).to_string(), city))
                    })
                    .flatten()
            });
            let Some((governor, city)) = appointment else {
                break;
            };
            let where_ = g
                .cities
                .get(&city)
                .map(|city| city.name.clone())
                .unwrap_or_else(|| format!("city {city}"));
            if g.apply(
                pid,
                &Action::AppointGovernor {
                    governor: Name::new(&governor),
                    city,
                },
            )
            .is_err()
            {
                break;
            }
            think!(self.journal(), Government, Decision, "Posting {} to {where_}", plain(&governor);
                   "the city the {} plan gets most from", plan.strategy.as_str());
        }

        self.relocate_governors_for_payoff(g, pid, plan);

        // Firaxis appoints a Governor and assigns its city as two asynchronous
        // player operations. The control mod submits the assignment from the
        // appointment callback, but the completed Rome run proved that the
        // request can report success without sticking: Moksha stayed idle from
        // t22 through t243 and Victor from t83 through t229. On the next turn
        // the authoritative mirror exposes `city: None`; retry it even though
        // there is no new title to spend. Ordinary CIVVIS games never need this
        // because `AppointGovernor` installs the city atomically.
        if self.live_governor_assignment_adapter {
            // A Governor an enemy spy has neutralized comes back unseated and
            // cannot take a post until it recovers, so the retry waits for it:
            // each refused request is a strike, and three strike the order out
            // for ten turns (`ORDER_REFUSAL_COOLDOWN_TURNS`). Live King
            // civvis-20261005T141932Z (game 135) sent Victor's post three times
            // in its neutralized turn 142 and not again until 152, seven turns
            // after he recovered; in game 136 Hamilton flipped at turn 145
            // with Victor recovered and unposted since 141.
            let unassigned = g.players[pid]
                .governor_roster
                .iter()
                .filter(|(_, state)| state.city.is_none() && state.disabled_until <= g.turn)
                .map(|(governor, _)| governor.to_string())
                .collect::<Vec<_>>();
            for governor in unassigned {
                let Some(city) = self.best_governor_city(g, pid, &governor, plan) else {
                    continue;
                };
                if g.apply(
                    pid,
                    &Action::ReassignGovernor {
                        governor: Name::new(&governor),
                        city,
                    },
                )
                .is_ok()
                {
                    let where_ = g
                        .cities
                        .get(&city)
                        .map(|city| city.name.clone())
                        .unwrap_or_else(|| format!("city {city}"));
                    think!(self.journal(), Government, Decision,
                           "Retrying {}'s post to {where_}", plain(&governor);
                           "Firaxis still reports the appointed Governor as unassigned");
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "loyalty_policy_tests.rs"]
mod loyalty_policy_tests;

#[cfg(test)]
mod tests;
