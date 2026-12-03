//! The policy deck and Dedications: which cards to hold and which Dedications
//! to take.
//!
//! A deck is judged by what the empire is worth holding it, as the engine
//! computes it: `empire_reading` values the empire for a set of weights, the
//! difference across a candidate card is that card's whole effect
//! (`policy_card_score`), `reading_with_policy_trace` keeps the unchanged
//! baseline each candidate is compared against, and `revise_policy_deck`
//! holds or changes the deck. Dedications are chosen by `choose_dedications`
//! and, for `golden-dedication-serves-the-conquest`, by
//! `choose_conquest_dedications`.
//!
//! Moved verbatim out of `ai.rs` (2026-11-05). `ai.rs` imports everything
//! here, so every path is unchanged; items the rest of `ai` uses are
//! `pub(super)`.

use super::*;
use crate::rules::Yields;
use crate::shared_sort::SharedSort;

pub(super) const POLICY_PRIORITY: [&str; 20] = [
    "urban_planning",
    "colonization",
    "ilkum",
    "feudal_contract",
    "agoge",
    "discipline",
    "god_king",
    "insulae",
    "meritocracy",
    "serfdom",
    "conscription",
    "bastions",
    "retainers",
    "town_charters",
    "craftsmen",
    "maritime_industries",
    "maneuver",
    "limes",
    "survey",
    "strategos",
];

/// Turns between re-examinations of a deck that is already full. Each review
/// costs one empire valuation per candidate card, and the answer moves on the
/// scale of a civic unlocking, not of a turn passing.
pub(super) const POLICY_REVIEW_EVERY: u32 = 8;

/// `deck-prices-growth`: a point of growth surplus is priced at this share of
/// the Food weight, on top of the Food itself. Live Immortal 2026-10-30/31
/// (seats alive past t120): 32-42% of our cities grew at half or a quarter
/// for housing and 22-28% were short of Amenities at t80-t140, our citizens
/// per city stood at 0.68-0.77 of the production leader's, and the deck
/// slotted Insulae in 1 of the 99 t80 seats that held it and Retainers in 18
/// of 89.
pub(super) const DECK_GROWTH_FOOD_SHARE: f64 = 1.0;

/// A policy review has only a few dozen independent cards, while each active
/// worker needs a full private game snapshot. Four branches are the measured
/// knee on the deployment-shaped single-game workload; use the rest of the
/// persistent pool for wider unit, tactical, purchase, and visibility work.
const POLICY_SCORE_MAX_WORKERS: usize = 4;

/// What `pid`'s empire is worth to `w` right now, in yield-equivalent points.
///
/// Read either side of a candidate card, the difference is that card's entire
/// effect **as the engine computes it** — district adjacency percentages,
/// unit-era windows, per-city production multipliers and all. Nothing here
/// names an effect key, so the 125-card catalogue and every card a mod adds
/// are covered by construction, and a card whose effect the engine does not
/// implement scores exactly zero instead of scoring its own documentation.
///
/// This is a counterfactual, which is the only kind of estimate this
/// repository has ever got value from: the card is applied and the result
/// measured, rather than a regression predicting what cards tend to accompany
/// winning. `docs/SUPERHUMAN.md` §0 is the evidence for preferring the former.
#[cfg(test)]
pub(super) fn empire_reading(
    g: &Game,
    pid: usize,
    w: &Weights,
    net_maintenance: bool,
    player_income: bool,
) -> f64 {
    // A card counterfactual is a read-only whole-empire sweep. Keep one memo
    // scope over it so the city-yield and ownership derivations shared by its
    // cities are answered once, then drop it before the caller changes cards.
    let _memo = g.query_memo();
    let mut value = 0.0;
    for cid in g.player_city_ids(pid) {
        let (yields, growth) = city_reading(g, pid, w, cid);
        value += yields;
        if let Some(growth) = growth {
            value += growth;
        }
    }
    empire_terms(g, pid, w, net_maintenance, player_income).finish(w, value)
}

/// One city's share of [`empire_reading`], as the two terms it adds: the
/// yields toward what the city builds, and its growth when that is priced.
/// Kept as two because the reading adds them one after the other, and
/// floating-point addition does not regroup.
#[cfg(test)]
pub(super) fn city_reading(g: &Game, pid: usize, w: &Weights, cid: u32) -> (f64, Option<f64>) {
    let y = g.city_yields(cid);
    // Production is read as production *toward what this city is actually
    // building*. `city_yields` carries flat adders -- Urban Planning's
    // `city_production` -- but the whole `*_production_pct` family reaches
    // the game only through `item_prod_mult`, so without this factor Agoge,
    // Colonization, Ilkum, Maritime Industries, Limes and
    // Maneuver all score exactly 0.0 and lose every tie to a card worth a
    // rounding error of gold. That is the failure `PolicyAi` was retired
    // for, one layer up.
    let queued = g.cities.get(&cid).and_then(|city| city.queue.first());
    let toward_item = g.item_prod_mult(pid, cid, queued);
    let yields = w.pol_food * y.food
        + w.pol_production * y.production * toward_item
        + w.pol_gold * y.gold
        + w.pol_science * y.science
        + w.pol_culture * y.culture
        + w.pol_faith * y.faith;
    // `deck-prices-growth`: the Food that reaches the growth bank after
    // the housing, amenity and loyalty throttles. Skipped at zero, so the
    // shipped reading is untouched.
    let growth = if w.pol_growth != 0.0 {
        g.cities.get(&cid).map(|city| {
            let surplus = g.city_growth_surplus(
                pid,
                cid,
                y.food,
                g.city_housing(city),
                g.city_amenity_surplus(city),
            );
            w.pol_growth * surplus.max(0.0)
        })
    } else {
        None
    };
    (yields, growth)
}

/// The empire-wide terms of [`empire_reading`], each as it is added after the
/// cities: observed adjustments, the army's strength, influence, unit
/// maintenance and policy income paid to the player.
#[derive(Clone, Copy)]
pub(super) struct EmpireTerms {
    observed: Option<f64>,
    strength: f64,
    influence: f64,
    maintenance: f64,
    income: f64,
}

impl EmpireTerms {
    /// `value`, the cities' terms summed in order, with these added in
    /// [`empire_reading`]'s order.
    fn finish(self, w: &Weights, mut value: f64) -> f64 {
        if let Some(observed) = self.observed {
            value += observed;
        }
        value + w.pol_military * self.strength + w.pol_influence * self.influence - self.maintenance
            + self.income
    }
}

#[cfg(test)]
pub(super) fn empire_terms(
    g: &Game,
    pid: usize,
    w: &Weights,
    net_maintenance: bool,
    player_income: bool,
) -> EmpireTerms {
    let observed = g.observed_yield_adjustments.get(&pid).map(|y| {
        w.pol_food * y.food
            + w.pol_production * y.production
            + w.pol_gold * y.gold
            + w.pol_science * y.science
            + w.pol_culture * y.culture
            + w.pol_faith * y.faith
    });
    // Combat cards move no yield. Ask the units themselves instead: a card
    // worth +5 strength to a standing army is visible here and nowhere else.
    let mut strength = 0.0;
    for uid in g.player_unit_ids(pid) {
        if let Some(unit) = g.units.get(&uid) {
            strength += g.unit_strength(unit, false) + g.unit_strength(unit, true);
        }
    }
    // Influence is neither a city yield nor unit strength, so a card whose
    // whole effect is `influence_per_turn` reads bit-identical either side of
    // the counterfactual and scores exactly 0.0 -- the same failure the
    // `*_production_pct` family had before `item_prod_mult` was folded in
    // above, and it silences an entire slot category. Ten of the seventeen
    // diplomatic cards name no yield in any effect key, `charismatic_leader`
    // (+2 influence) and `gunboat_diplomacy` (+4) among them.
    //
    // It is worth seeing because influence is the whole envoy economy. #602
    // measured suzerainty of every met city-state at **56.7% against a 22.7%
    // control**, p=0.0000 over 400 maps -- the largest ceiling in this
    // repository. #608 found the envoy pool at 0.00 unspent on every sample
    // and the agent suzerain of 3% of the city-states it meets, so the gap is
    // income, not placement. #612 found `charismatic_leader` unlocked on 63.7%
    // of turns with an open diplomatic slot on 49.1% -- and slotted on 0.0%.
    //
    // Read as a rate, because that is what a card changes. The stock is
    // `player.influence`, which the counterfactual cannot move in one turn.
    //
    // Only the policy term appears. `city_state_influence` sums three sources
    // -- the government's `influence_per_turn`, this, and the `influence_points`
    // buildings -- but slotting a card moves neither of the other two, so they
    // are identical either side of the counterfactual and cancel exactly in
    // the difference. Including them would add a large constant to both
    // readings and change no ranking.
    // Maintenance is gold the empire pays, not gold a city yields, so a
    // card whose whole effect is `unit_maintenance_discount` — Conscription,
    // Levee en Masse — reads identical either side of the counterfactual and
    // scores exactly 0.0, the same silence `influence_per_turn` had above.
    // (The `item_prod_mult` comment above used to claim Conscription too;
    // that was wrong — the discount never touches production.) Subtract the
    // empire's own unit bill at the gold weight: for every card that does not
    // move maintenance the bill is identical either side and cancels exactly,
    // so no other ranking changes. Behind `maintenance_aware_deck` so the
    // entrant `advanced_maintenance_deck` can price it first.
    let maintenance = if net_maintenance {
        w.pol_gold * g.unit_gold_maintenance(pid)
    } else {
        0.0
    };
    // `merchant-confederation-earns-its-slot`: policy income paid to the
    // PLAYER is no line of any city's ledger (`Game::player_policy_yields`),
    // so the sweep above read Merchant Confederation's Gold per Envoy and
    // Raj's yields per tributary as nothing, the policy trace marked both
    // cards inert, and they scored exactly 0.0 -- the silence influence and
    // maintenance had above. 165 live runs from 10-13: Merchant
    // Confederation available in 137, slotted in none, 7,300 turns at 15 or
    // more placed Envoys (about 216,000 Gold) behind Charismatic Leader's
    // unweighted influence. For every card that pays no player income the
    // term is identical either side and cancels exactly.
    let income = if player_income {
        let y = g.player_policy_yields(pid);
        w.pol_food * y.food
            + w.pol_production * y.production
            + w.pol_gold * y.gold
            + w.pol_science * y.science
            + w.pol_culture * y.culture
            + w.pol_faith * y.faith
    } else {
        0.0
    };
    EmpireTerms {
        observed,
        strength,
        influence: g.policy_effect(pid, crate::name!("influence_per_turn")),
        maintenance,
        income,
    }
}

/// Take the Dedications this age offers, best first.
///
/// Both AI tiers used to take `available_dedications(pid).next()` — the first
/// name in a `BTreeMap`, so every civilization in every game dedicated
/// alphabetically. In the Classical era that is Exodus of the Evangelists,
/// chosen by civilizations that have not founded a religion and never will.
///
/// The ranking is the civilization's own record. `projected_dedication_score`
/// asks what each Dedication *would have paid* over the era that just ended,
/// from a tally of trigger firings the engine keeps whether or not the trigger
/// was dedicated. That single number ranks both halves of the choice, because
/// a Dedication's two halves name the same activity: Free Inquiry counts your
/// Eurekas and then makes Eurekas worth more, To Arms counts your Corps kills
/// and then makes Corps cheaper. So the civilization that has been doing a
/// thing is the one both halves pay.
///
/// Which half is live still changes what the number *means*, and the engine
/// settles that: a Golden or Heroic Age normally banks no Era Score, so there
/// the tally is read purely as "which lane am I in". In a Normal or Dark Age it
/// is read literally, as the score that buys the next age. Georgia's Strength
/// in Unity is the explicit exception and keeps the literal ranking in every
/// age.
///
/// Ties — including the all-zero tie of a civilization whose first age arrives
/// before it has done anything the table counts — fall back to the alphabetical
/// order this code has always used, so the choice only moves where there is
/// evidence to move it.
pub(crate) fn choose_dedications(g: &mut Game, pid: usize, choice: DedicationChoice) {
    loop {
        let mut offered = g.available_dedications(pid);
        if offered.is_empty() {
            return;
        }
        // A Golden or Heroic Age normally banks no Era Score, so there the
        // projection is only a correlate of what the Golden half is worth —
        // and ranking on it is what lost the first gate. `Banking` keeps the
        // measured number where it is the literal objective and leaves the
        // rest alone. Georgia is the shipped exception: Strength in Unity also
        // pays the Normal-Age half during Golden and Heroic Ages.
        let banking = dedication_banks(g, pid);
        let rank = match choice {
            DedicationChoice::Alphabetical => false,
            DedicationChoice::Measured => true,
            DedicationChoice::Banking => banking,
        };
        if rank {
            offered.sort_by_shared(|left, right| {
                g.projected_dedication_score(pid, right)
                    .cmp(&g.projected_dedication_score(pid, left))
                    .then(left.cmp(right))
            });
        }
        let mut progressed = false;
        for dedication in offered {
            if g.apply(
                pid,
                &Action::ChooseDedication {
                    dedication: Name::new(&dedication),
                },
            )
            .is_ok()
            {
                progressed = true;
                break;
            }
        }
        if !progressed {
            return;
        }
    }
}

/// Whether this age's Dedication is read as the Era Score it banks: a Normal
/// or Dark Age, or Georgia's Strength in Unity in any age. See
/// [`choose_dedications`].
fn dedication_banks(g: &Game, pid: usize) -> bool {
    !matches!(g.players[pid].age.as_str(), "golden" | "heroic")
        || g.civ_effect(pid, crate::name!("golden_dedication_era_score")) > 0.0
}

/// `golden-dedication-serves-the-conquest`: the Golden-half order a
/// domination seat takes its Golden and Heroic Age Dedications in.
///
/// Under `Banking` a Golden or Heroic Age does not rank, so the choice falls
/// to the alphabetical tie-break, which leads with Exodus of the Evangelists.
/// Over the 10-04/05 live King control runs (88 games) Exodus took 57 of 81
/// Medieval Golden Ages, and the Heroic Ages took Exodus, Free Inquiry and
/// Monumentality in that order. Exodus's Golden half moves Missionaries and
/// pays Great Prophet points, which a seat with no religion never spends.
/// The order puts first the halves a conquest spends: To Arms! (+25%
/// Production toward military units, +50% combat experience), Sky and Stars
/// (air experience and the flight Eurekas the air surge rides), Monumentality
/// (Settlers and Builders 30% cheaper and bought with Faith, Builders +2
/// Movement), then the economy, with Exodus last.
pub(crate) const CONQUEST_GOLDEN_DEDICATIONS: [&str; 12] = [
    "to_arms",
    "sky_and_stars",
    "monumentality",
    "free_inquiry",
    "reform_the_coinage",
    "heartbeat_of_steam",
    "automaton_warfare",
    "pen_brush_and_voice",
    "hic_sunt_dracones",
    "bodyguard_of_lies",
    "wish_you_were_here",
    "exodus_of_the_evangelists",
];

/// `golden-dedication-serves-the-conquest`: in a Golden or Heroic Age, take
/// the offered Dedications in [`CONQUEST_GOLDEN_DEDICATIONS`] order (a name
/// the list does not carry goes after it, alphabetically). In an age that
/// banks Era Score, defer to [`choose_dedications`] with `fallback`, so that
/// choice is unchanged. Returns the Dedications this call chose by the
/// conquest order.
pub(crate) fn choose_conquest_dedications(
    g: &mut Game,
    pid: usize,
    fallback: DedicationChoice,
) -> Vec<Name> {
    if pid >= g.players.len() || dedication_banks(g, pid) {
        choose_dedications(g, pid, fallback);
        return Vec::new();
    }
    let place = |name: &Name| {
        CONQUEST_GOLDEN_DEDICATIONS
            .iter()
            .position(|preferred| *preferred == name.as_str())
            .unwrap_or(CONQUEST_GOLDEN_DEDICATIONS.len())
    };
    let mut chosen = Vec::new();
    loop {
        let mut offered = g.available_dedications(pid);
        if offered.is_empty() {
            return chosen;
        }
        offered.sort_by_shared(|left, right| place(left).cmp(&place(right)).then(left.cmp(right)));
        let Some(dedication) = offered.into_iter().find(|dedication| {
            g.apply(
                pid,
                &Action::ChooseDedication {
                    dedication: *dedication,
                },
            )
            .is_ok()
        }) else {
            return chosen;
        };
        chosen.push(dedication);
    }
}

/// Hold the deck the empire is worth most with, and change it when that
/// changes.
///
/// The predecessor of this function tried twenty hard-coded cards in a fixed
/// order, and only while a slot stood empty — so a deck filled once in the
/// Ancient era and `policies_fit` refused every later card for the rest of the
/// game. Measured over 64 seat-games (`src/bin/policy_census.rs`), an average
/// seat unlocked 42.0 cards and played 7.3 of them.
///
/// Ordering falls back to `POLICY_PRIORITY` on ties, so wherever the
/// counterfactual is silent — a card the engine gives no effect — the choice
/// is exactly the one this code has always made.
/// Score one candidate against the policy slate the review started with.
///
/// The caller restores the exact initial slate before the next score, making
/// candidate values independent. That lets a headless controller evaluate
/// this expensive counterfactual batch on worker-private game snapshots while
/// retaining the serial candidate order and deck commit below.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(super) fn policy_card_score(
    g: &mut Game,
    pid: usize,
    w: &Weights,
    candidate: &(usize, String, Name),
    current_reading: f64,
    reads: &PolicyReadSet,
    net_maintenance: bool,
    player_income: bool,
) -> (f64, usize, String, Name) {
    let (priority, slot, card) = candidate;
    let incumbent = g.players[pid].policies.contains(card);
    // Every candidate shares one side of the counterfactual: an available
    // card is compared with the current slate, while an incumbent is compared
    // with the current slate after removing that card.  The old scorer walked
    // the whole empire for both sides on every card, repeating the unchanged
    // side dozens of times during one review.  Carrying the current reading
    // into the batch makes the score incremental: one whole-empire sweep for a
    // challenger, and one removal sweep for an incumbent.  The authoritative
    // candidate order and the exact `empire_reading` arithmetic are unchanged.
    // The other side of the counterfactual is also already known whenever the
    // card cannot reach anything `empire_reading` reads. `reads` is the record
    // of every question the unchanged sweep asked the deck; a card naming none
    // of those keys and none of those card names leaves every lookup returning
    // the value it already returned, so the two runs stay in lockstep and the
    // sweep lands on the same bits. Ten Great-Person, envoy and espionage
    // cards move only quantities this reading never looks at, and the review
    // used to pay a whole-empire sweep to rediscover that once per card, every
    // eight turns, for the rest of the game.
    let (without, with) = if reads.card_is_inert(&g.rules, *card) {
        (current_reading, current_reading)
    } else if incumbent {
        // `board_written` on both sides of each what-if: this seat's own
        // cities are never kept, but an ally's or a trade partner's are, and
        // nothing read under the rearranged deck may answer for the real one.
        g.players[pid].policies.remove(card);
        g.board_written();
        let without = empire_reading(g, pid, w, net_maintenance, player_income);
        g.players[pid].policies.insert(*card);
        g.board_written();
        (without, current_reading)
    } else {
        g.players[pid].policies.insert(*card);
        g.board_written();
        let with = empire_reading(g, pid, w, net_maintenance, player_income);
        g.players[pid].policies.remove(card);
        g.board_written();
        (current_reading, with)
    };
    let gain = with - without;
    // A sitting card keeps its slot unless beaten by the margin. Without
    // this the deck reshuffles on arithmetic noise every review.
    let hysteresis = if incumbent {
        w.pol_swap_margin * gain.abs()
    } else {
        0.0
    };
    (gain + hysteresis, *priority, slot.clone(), *card)
}

fn weighted_city_yields(w: &Weights, y: Yields, toward_item: f64) -> f64 {
    w.pol_food * y.food
        + w.pol_production * y.production * toward_item
        + w.pol_gold * y.gold
        + w.pol_science * y.science
        + w.pol_culture * y.culture
        + w.pol_faith * y.faith
}

fn city_growth_term(g: &Game, pid: usize, w: &Weights, cid: u32, food: f64) -> Option<f64> {
    if w.pol_growth == 0.0 {
        return None;
    }
    g.cities.get(&cid).map(|city| {
        let surplus = g.city_growth_surplus(
            pid,
            cid,
            food,
            g.city_housing(city),
            g.city_amenity_surplus(city),
        );
        w.pol_growth * surplus.max(0.0)
    })
}

fn empire_army_strength(g: &Game, pid: usize) -> f64 {
    let mut strength = 0.0;
    for uid in g.player_unit_ids(pid) {
        if let Some(unit) = g.units.get(&uid) {
            strength += g.unit_strength(unit, false) + g.unit_strength(unit, true);
        }
    }
    strength
}

fn empire_unit_maintenance(g: &Game, pid: usize, w: &Weights, net_maintenance: bool) -> f64 {
    if net_maintenance {
        w.pol_gold * g.unit_gold_maintenance(pid)
    } else {
        0.0
    }
}

fn empire_player_income(g: &Game, pid: usize, w: &Weights, player_income: bool) -> f64 {
    if player_income {
        let y = g.player_policy_yields(pid);
        w.pol_food * y.food
            + w.pol_production * y.production
            + w.pol_gold * y.gold
            + w.pol_science * y.science
            + w.pol_culture * y.culture
            + w.pol_faith * y.faith
    } else {
        0.0
    }
}

struct CityPart {
    cid: u32,
    city_yields: Yields,
    yields_reads: PolicyReadSet,
    toward_item: f64,
    prod_reads: PolicyReadSet,
    growth: Option<f64>,
    growth_reads: PolicyReadSet,
    term_yields: f64,
}

struct EmpireParts {
    observed: Option<f64>,
    strength: f64,
    strength_reads: PolicyReadSet,
    influence: f64,
    influence_reads: PolicyReadSet,
    maintenance: f64,
    maintenance_reads: PolicyReadSet,
    income: f64,
    income_reads: PolicyReadSet,
}

/// [`empire_reading`] taken apart: each city's yields, item-production
/// multiplier, and growth term traced separately, plus each empire-wide term
/// traced separately.
///
/// ★★ SPLIT TRACES LET PRODUCTION CARDS SKIP `city_yields`.
/// Roughly two dozen policy cards (`agoge`, `colonization`, `ilkum`,
/// `feudal_contract`, `maneuver`, `limes`, `corvee`, `maritime_industries`,
/// etc.) only affect `item_prod_mult`, never `city_yields`. Tracing
/// `city_yields`, `item_prod_mult`, and `growth` separately lets those cards
/// reuse the cached `Yields` and pay only a ~50ns `item_prod_mult` call.
/// Likewise, splitting the four empire-wide terms lets influence, maintenance,
/// and envoy-income cards skip recomputing `unit_strength` across the army.
///
/// One shared `QueryMemo` serves the whole baseline build: the only two
/// empire-shared memos that consult the policy deck (`lux_alloc` and `powered`)
/// are warmed under `shared_reads` up front, and every city's yield/growth
/// inertness check requires `shared_reads` to be inert too.
pub(super) struct ReadingParts {
    shared_reads: PolicyReadSet,
    cities: Vec<CityPart>,
    empire: EmpireParts,
}

impl ReadingParts {
    #[cfg(test)]
    pub(super) fn new(
        g: &Game,
        pid: usize,
        w: &Weights,
        net_maintenance: bool,
        player_income: bool,
    ) -> Self {
        let mut probe = g.clone();
        Self::new_in_place(&mut probe, pid, w, net_maintenance, player_income)
    }

    /// Build directly on `g` without cloning the board. Taking `&mut Game`
    /// proves no outer `QueryMemo` guard is active, and `trace_policy_reads`
    /// bypasses kept derivations while recording.
    pub(super) fn new_in_place(
        g: &mut Game,
        pid: usize,
        w: &Weights,
        net_maintenance: bool,
        player_income: bool,
    ) -> Self {
        let _memo = g.query_memo();
        let cids = g.player_city_ids(pid);

        // Warm empire-shared policy-reading memos (`powered` and `lux_alloc`)
        // once under a shared trace so every city shares them without
        // repeating luxury allocation C times or missing a shared policy read.
        let shared_trace = g.trace_policy_reads(pid);
        for &cid in &cids {
            if let Some(city) = g.cities.get(&cid) {
                let _ = g.city_is_powered(city);
            }
        }
        if let Some(first_city) = cids.first().and_then(|cid| g.cities.get(cid)) {
            let _ = g.city_amenities(first_city);
        }
        let shared_reads = shared_trace.finish();

        let cities = cids
            .into_iter()
            .map(|cid| {
                let y_trace = g.trace_policy_reads(pid);
                let city_yields = g.city_yields(cid);
                let yields_reads = y_trace.finish();

                let queued = g.cities.get(&cid).and_then(|city| city.queue.first());
                let p_trace = g.trace_policy_reads(pid);
                let toward_item = g.item_prod_mult(pid, cid, queued);
                let prod_reads = p_trace.finish();

                let term_yields = weighted_city_yields(w, city_yields, toward_item);

                let (growth, growth_reads) = if w.pol_growth != 0.0 {
                    let g_trace = g.trace_policy_reads(pid);
                    let growth = city_growth_term(g, pid, w, cid, city_yields.food);
                    (growth, g_trace.finish())
                } else {
                    (None, PolicyReadSet::default())
                };

                CityPart {
                    cid,
                    city_yields,
                    yields_reads,
                    toward_item,
                    prod_reads,
                    growth,
                    growth_reads,
                    term_yields,
                }
            })
            .collect();

        let observed = g.observed_yield_adjustments.get(&pid).map(|y| {
            w.pol_food * y.food
                + w.pol_production * y.production
                + w.pol_gold * y.gold
                + w.pol_science * y.science
                + w.pol_culture * y.culture
                + w.pol_faith * y.faith
        });

        let s_trace = g.trace_policy_reads(pid);
        let strength = empire_army_strength(g, pid);
        let strength_reads = s_trace.finish();

        let i_trace = g.trace_policy_reads(pid);
        let influence = g.policy_effect(pid, crate::name!("influence_per_turn"));
        let influence_reads = i_trace.finish();

        let (maintenance, maintenance_reads) = if net_maintenance {
            let m_trace = g.trace_policy_reads(pid);
            let maintenance = empire_unit_maintenance(g, pid, w, true);
            (maintenance, m_trace.finish())
        } else {
            (0.0, PolicyReadSet::default())
        };

        let (income, income_reads) = if player_income {
            let inc_trace = g.trace_policy_reads(pid);
            let income = empire_player_income(g, pid, w, true);
            (income, inc_trace.finish())
        } else {
            (0.0, PolicyReadSet::default())
        };

        ReadingParts {
            shared_reads,
            cities,
            empire: EmpireParts {
                observed,
                strength,
                strength_reads,
                influence,
                influence_reads,
                maintenance,
                maintenance_reads,
                income,
                income_reads,
            },
        }
    }

    /// The reading of the unchanged deck: [`empire_reading`]'s own sum.
    pub(super) fn reading(&self, w: &Weights) -> f64 {
        let mut value = 0.0;
        for part in &self.cities {
            value += part.term_yields;
            if let Some(growth) = part.growth {
                value += growth;
            }
        }
        EmpireTerms {
            observed: self.empire.observed,
            strength: self.empire.strength,
            influence: self.empire.influence,
            maintenance: self.empire.maintenance,
            income: self.empire.income,
        }
        .finish(w, value)
    }

    /// Whether `card` is inert for every part: then no reading moves.
    fn inert(&self, g: &Game, card: Name) -> bool {
        let rules = &g.rules;
        if !self.shared_reads.card_is_inert(rules, card)
            || !self.empire.strength_reads.card_is_inert(rules, card)
            || !self.empire.influence_reads.card_is_inert(rules, card)
            || !self.empire.maintenance_reads.card_is_inert(rules, card)
            || !self.empire.income_reads.card_is_inert(rules, card)
        {
            return false;
        }
        self.cities.iter().all(|part| {
            part.yields_reads.card_is_inert(rules, card)
                && part.prod_reads.card_is_inert(rules, card)
                && part.growth_reads.card_is_inert(rules, card)
        })
    }

    /// [`empire_reading`] on `g`, whose deck differs from the one these parts
    /// were taken on by `card` alone: each sub-part the card cannot reach keeps
    /// its cached value, every other is read again, and the terms are added in
    /// [`empire_reading`]'s exact order.
    fn reading_with(
        &self,
        g: &Game,
        pid: usize,
        w: &Weights,
        card: Name,
        net_maintenance: bool,
        player_income: bool,
    ) -> f64 {
        let _memo = g.query_memo();
        let rules = &g.rules;
        let shared_inert = self.shared_reads.card_is_inert(rules, card);
        let mut value = 0.0;
        for part in &self.cities {
            let yields_inert = shared_inert && part.yields_reads.card_is_inert(rules, card);
            let prod_inert = part.prod_reads.card_is_inert(rules, card);
            let (y, term_yields) = if yields_inert && prod_inert {
                (part.city_yields, part.term_yields)
            } else {
                let y = if yields_inert {
                    part.city_yields
                } else {
                    g.city_yields(part.cid)
                };
                let toward_item = if prod_inert {
                    part.toward_item
                } else {
                    let queued = g.cities.get(&part.cid).and_then(|city| city.queue.first());
                    g.item_prod_mult(pid, part.cid, queued)
                };
                (y, weighted_city_yields(w, y, toward_item))
            };
            let growth = if w.pol_growth == 0.0 {
                None
            } else if yields_inert && part.growth_reads.card_is_inert(rules, card) {
                part.growth
            } else {
                city_growth_term(g, pid, w, part.cid, y.food)
            };
            value += term_yields;
            if let Some(growth) = growth {
                value += growth;
            }
        }
        let strength = if self.empire.strength_reads.card_is_inert(rules, card) {
            self.empire.strength
        } else {
            empire_army_strength(g, pid)
        };
        let influence = if self.empire.influence_reads.card_is_inert(rules, card) {
            self.empire.influence
        } else {
            g.policy_effect(pid, crate::name!("influence_per_turn"))
        };
        let maintenance =
            if !net_maintenance || self.empire.maintenance_reads.card_is_inert(rules, card) {
                self.empire.maintenance
            } else {
                empire_unit_maintenance(g, pid, w, true)
            };
        let income = if !player_income || self.empire.income_reads.card_is_inert(rules, card) {
            self.empire.income
        } else {
            empire_player_income(g, pid, w, true)
        };
        EmpireTerms {
            observed: self.empire.observed,
            strength,
            influence,
            maintenance,
            income,
        }
        .finish(w, value)
    }
}

/// [`policy_card_score`] for a review that took [`ReadingParts`].
#[allow(clippy::too_many_arguments)]
pub(super) fn policy_card_score_by_parts(
    g: &mut Game,
    pid: usize,
    w: &Weights,
    candidate: &(usize, String, Name),
    parts: &ReadingParts,
    current_reading: f64,
    net_maintenance: bool,
    player_income: bool,
) -> (f64, usize, String, Name) {
    let (priority, slot, card) = candidate;
    let incumbent = g.players[pid].policies.contains(card);
    let (without, with) = if parts.inert(g, *card) {
        (current_reading, current_reading)
    } else if incumbent {
        g.players[pid].policies.remove(card);
        g.board_written();
        let without = parts.reading_with(g, pid, w, *card, net_maintenance, player_income);
        g.players[pid].policies.insert(*card);
        g.board_written();
        (without, current_reading)
    } else {
        g.players[pid].policies.insert(*card);
        g.board_written();
        let with = parts.reading_with(g, pid, w, *card, net_maintenance, player_income);
        g.players[pid].policies.remove(card);
        g.board_written();
        (current_reading, with)
    };
    let gain = with - without;
    let hysteresis = if incumbent {
        w.pol_swap_margin * gain.abs()
    } else {
        0.0
    };
    (gain + hysteresis, *priority, slot.clone(), *card)
}

/// The unchanged reading every candidate is compared against, together with
/// the record of what it asked `pid`'s policy deck.
///
/// The trace costs one interned-name or one string comparison per policy
/// question of one sweep the review runs anyway, and it is what lets
/// [`policy_card_score`] answer a card without running a second one.
#[cfg(test)]
pub(super) fn reading_with_policy_trace(
    g: &Game,
    pid: usize,
    w: &Weights,
    net_maintenance: bool,
    player_income: bool,
) -> (f64, PolicyReadSet) {
    let trace = g.trace_policy_reads(pid);
    let reading = empire_reading(g, pid, w, net_maintenance, player_income);
    let reads = trace.finish();
    (reading, reads)
}

pub(super) fn revise_policy_deck(
    g: &mut Game,
    pid: usize,
    w: &Weights,
    pool: Option<&WorkPool>,
    net_maintenance: bool,
    player_income: bool,
    force_review: bool,
) {
    if g.host_policy_change_blocked(pid) {
        return;
    }
    let force_review = force_review || g.host_policy_change_window(pid) == Some(true);
    let slots = g.gov_slots(pid);
    let total = slots.military + slots.economic + slots.diplomatic + slots.wildcard;
    if total <= 0 {
        return;
    }
    if w.policy_deck == PolicyDeck::Empty {
        return;
    }
    if w.policy_deck == PolicyDeck::Legacy {
        if (g.players[pid].policies.len() as i64) < total {
            for card in POLICY_PRIORITY {
                let _ = g.apply(
                    pid,
                    &Action::SlotPolicy {
                        policy: Name::new(card),
                    },
                );
            }
        }
        return;
    }
    let held: Vec<Name> = g.players[pid].policies.iter().cloned().collect();
    if held.len() as i64 >= total && !g.turn.is_multiple_of(POLICY_REVIEW_EVERY) && !force_review {
        return;
    }

    let mut candidates = g.available_policies(pid);
    candidates.extend(held.iter().cloned());
    candidates.sort();
    candidates.dedup();

    let rank = |card: &str| {
        POLICY_PRIORITY
            .iter()
            .position(|entry| *entry == card)
            .unwrap_or(POLICY_PRIORITY.len())
    };

    let candidates: Vec<(usize, String, Name)> = candidates
        .into_iter()
        .filter_map(|card| {
            g.rules
                .policies
                .get(&card)
                .map(|spec| (rank(&card), spec.slot.clone(), card))
        })
        .collect();
    let mut scored: Vec<(f64, usize, String, Name)> =
        match pool.filter(|pool| pool.threads() > 1 && candidates.len() > 1) {
            Some(pool) => {
                // `Game` has worker-local RefCell caches and cannot be shared.
                // One snapshot per active worker keeps those caches private while
                // the pool's shared cursor balances uneven candidate costs.
                let active = pool
                    .threads()
                    .min(candidates.len())
                    .min(POLICY_SCORE_MAX_WORKERS);
                let states = (0..active).map(|_| g.clone()).collect::<Vec<_>>();
                let weights = w.clone();
                pool.map_stateful_limited(
                    candidates.len(),
                    POLICY_SCORE_MAX_WORKERS,
                    states,
                    move |mut branch, indices| {
                        // The branch is reused for all indices claimed by this
                        // worker. Build split parts once on the worker's own
                        // snapshot so each candidate only re-reads the exact
                        // city/empire sub-parts it can affect.
                        let parts = ReadingParts::new_in_place(
                            &mut branch,
                            pid,
                            &weights,
                            net_maintenance,
                            player_income,
                        );
                        let current_reading = parts.reading(&weights);
                        indices
                            .map(|index| {
                                (
                                    index,
                                    policy_card_score_by_parts(
                                        &mut branch,
                                        pid,
                                        &weights,
                                        &candidates[index],
                                        &parts,
                                        current_reading,
                                        net_maintenance,
                                        player_income,
                                    ),
                                )
                            })
                            .collect()
                    },
                )
            }
            None => {
                let parts = ReadingParts::new_in_place(g, pid, w, net_maintenance, player_income);
                let current_reading = parts.reading(w);
                candidates
                    .iter()
                    .map(|candidate| {
                        policy_card_score_by_parts(
                            g,
                            pid,
                            w,
                            candidate,
                            &parts,
                            current_reading,
                            net_maintenance,
                            player_income,
                        )
                    })
                    .collect()
            }
        };

    scored.sort_by_shared(|a, b| {
        b.0.partial_cmp(&a.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.1.cmp(&b.1))
            .then(a.3.cmp(&b.3))
    });

    let mut room = [slots.military, slots.economic, slots.diplomatic];
    let mut wildcard = slots.wildcard;
    let mut target: std::collections::BTreeSet<Name> = Default::default();
    for (_, _, slot, card) in &scored {
        let kind = match slot.as_str() {
            "military" => 0,
            "economic" => 1,
            "diplomatic" => 2,
            _ => 3, // a Wildcard card fits only a Wildcard slot
        };
        if kind < 3 && room[kind] > 0 {
            room[kind] -= 1;
            target.insert(*card);
        } else if wildcard > 0 {
            wildcard -= 1;
            target.insert(*card);
        }
    }

    for card in held {
        if !target.contains(&card) {
            let _ = g.apply(pid, &Action::UnslotPolicy { policy: card });
        }
    }
    for card in &target {
        if !g.players[pid].policies.contains(card) {
            let _ = g.apply(pid, &Action::SlotPolicy { policy: *card });
        }
    }
    // Floor: whatever the assignment above left empty, fill the way this code
    // always has. An empty slot is strictly worse than a card of unknown worth,
    // and this guarantees the change can never reduce occupancy.
    if (g.players[pid].policies.len() as i64) < total {
        for card in POLICY_PRIORITY {
            let _ = g.apply(
                pid,
                &Action::SlotPolicy {
                    policy: Name::new(card),
                },
            );
        }
    }
}

#[cfg(test)]
mod parts_tests;
