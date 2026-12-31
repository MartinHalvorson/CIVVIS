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
use crate::game::QueryTables;
use crate::rules::Yields;
use crate::shared_sort::SharedSort;

#[cfg(test)]
mod host_maintenance_tests;
mod industrial_age;
mod information_age;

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
pub(super) fn city_reading(g: &Game, pid: usize, w: &Weights, cid: u32) -> (f64, Option<f64>) {
    price_city(g, pid, w, cid, g.city_yields(cid))
}

fn price_city(g: &Game, pid: usize, w: &Weights, cid: u32, y: Yields) -> (f64, Option<f64>) {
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

pub(super) fn empire_terms(
    g: &Game,
    pid: usize,
    w: &Weights,
    net_maintenance: bool,
    player_income: bool,
) -> EmpireTerms {
    let observed = g.yield_correction(pid).map(|y| {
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
    // so no other ranking changes. Both sides must read the per-unit
    // prices, including the trace of the unchanged deck. Using the host's
    // current total there hides the discount from the trace, so the
    // scorer skips the challenger before it even tries the new deck.
    let maintenance = if net_maintenance {
        w.pol_gold * g.modeled_unit_maintenance(pid)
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
    let income = empire_terms_income(g, pid, w, player_income);
    let has_city_states = g.players.iter().any(|p| p.alive && p.is_city_state());
    EmpireTerms {
        observed,
        strength,
        influence: if has_city_states {
            g.policy_effect(pid, "influence_per_turn")
        } else {
            0.0
        },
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
/// Ties fall back to alphabetical order. When the native history has no
/// tally, Banking can use a route in the Industrial Era or a Spy in the
/// Information Era.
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
            let mut scored: Vec<(i64, Name)> = offered
                .into_iter()
                .map(|d| {
                    let s = g.projected_dedication_score(pid, &d);
                    (s, d)
                })
                .collect();
            scored.sort_by_shared(|left, right| right.0.cmp(&left.0).then(left.1.cmp(&right.1)));
            offered = scored.into_iter().map(|(_, d)| d).collect();
            if choice == DedicationChoice::Banking {
                industrial_age::prefer_active_route_on_tie(g, pid, &mut offered);
                information_age::prefer_spy_on_tie(g, pid, &mut offered);
            }
        }
        let mut progressed = false;
        for dedication in offered {
            if g.apply(pid, &Action::ChooseDedication { dedication })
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
        || g.civ_effect(pid, "golden_dedication_era_score") > 0.0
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

/// Under BBG 7.5.1, `COMMEMORATION_RELIGIOUS` (`exodus_of_the_evangelists`) is
/// replaced by Drums of War (+15% military Production, +2 Horses/Iron/Niter,
/// Culture on kills), and Hic Sunt Dracones buffs all newly settled cities.
pub(crate) const BBG_CONQUEST_GOLDEN_DEDICATIONS: [&str; 12] = [
    "to_arms",
    "exodus_of_the_evangelists",
    "sky_and_stars",
    "hic_sunt_dracones",
    "monumentality",
    "heartbeat_of_steam",
    "free_inquiry",
    "pen_brush_and_voice",
    "reform_the_coinage",
    "automaton_warfare",
    "bodyguard_of_lies",
    "wish_you_were_here",
];

/// Total Production per turn that Golden Age `heartbeat_of_steam` adds across
/// `pid`'s active Campuses (`COMMEMORATION_INUDSTRIAL_GA_CAMPUS_MODIFIER`:
/// Campus Science adjacency also provides Production; mirrors
/// `Game::city_yields` in `src/game/city.rs`).
fn heartbeat_of_steam_production(g: &Game, pid: usize) -> f64 {
    let campus = crate::name!("campus");
    let mut bonus = 0.0;
    for cid in g.player_city_ids(pid) {
        let city = &g.cities[&cid];
        for (&district, &pos) in &city.districts {
            if g.district_family(district) != campus {
                continue;
            }
            if g.map.get(pos).is_some_and(|t| t.pillaged) {
                continue;
            }
            let base_science = g.rules.districts[&district].yields.science;
            let total = g.district_yields(district, pos);
            bonus += (total.science - base_science).max(0.0);
        }
    }
    bonus
}

/// `golden-dedication-serves-the-conquest`: in a Golden or Heroic Age, take
/// the offered Dedications in [`CONQUEST_GOLDEN_DEDICATIONS`] order (a name
/// the list does not carry goes after it, alphabetically), promoting
/// `heartbeat_of_steam` to first when active Campus Science adjacency adds at
/// least 8 Production per turn at peace (or 18 while at war with a major). In
/// an age that banks Era Score, defer to [`choose_dedications`] with
/// `fallback`, so that choice is unchanged. Returns the Dedications this call
/// chose.
pub(crate) fn choose_conquest_dedications(
    g: &mut Game,
    pid: usize,
    fallback: DedicationChoice,
) -> Vec<Name> {
    if pid >= g.players.len() || dedication_banks(g, pid) {
        choose_dedications(g, pid, fallback);
        return Vec::new();
    }
    let order = if g.base_ruleset.uses_bbg() {
        &BBG_CONQUEST_GOLDEN_DEDICATIONS
    } else {
        &CONQUEST_GOLDEN_DEDICATIONS
    };
    let place = |name: &Name| {
        order
            .iter()
            .position(|preferred| *preferred == name.as_str())
            .unwrap_or(order.len())
    };
    let mut chosen = Vec::new();
    loop {
        let mut offered = g.available_dedications(pid);
        if offered.is_empty() {
            return chosen;
        }
        let steam = crate::name!("heartbeat_of_steam");
        let steam_wins = offered.contains(&steam) && {
            let prod = heartbeat_of_steam_production(g, pid);
            prod >= 8.0 && (!g.at_war_with_a_major(pid) || prod >= 18.0)
        };
        offered.sort_by_shared(|left, right| {
            let left_first = usize::from(!(steam_wins && *left == steam));
            let right_first = usize::from(!(steam_wins && *right == steam));
            left_first
                .cmp(&right_first)
                .then_with(|| place(left).cmp(&place(right)))
                .then_with(|| left.cmp(right))
        });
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
#[allow(clippy::too_many_arguments)]
#[cfg(test)]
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

/// [`empire_reading`] taken apart: each city's terms with the record of what
/// that city alone asked the policy deck, and the empire-wide terms with
/// theirs.
///
/// ★★ A CARD RE-READS ONLY THE CITIES IT CAN REACH. A card that is not inert
/// for the empire as a whole used to re-derive every city's yields, but
/// most cards are read by few of them: an adjacency card by the cities with
/// that district, a capital card by the capital, a combat card by none.
/// The same argument that lets [`PolicyReadSet::card_is_inert`] skip a card
/// for the whole sweep holds city by city, if each city's record is
/// complete. Within one memo scope, empire-shared derivations (the luxury
/// split across all cities, regional-building power lookups, and the first
/// city's local amenities) answer from the memo on subsequent cities without
/// touching the deck again. Pre-warming those shared derivations once under
/// a single memo scope on a fresh board clone captures every policy key they
/// depend on in `shared_reads` while avoiding O(C^2) luxury-split work.
pub(super) struct ReadingParts {
    cities: Vec<CityReading>,
    city_sum: f64,
    shared_reads: PolicyReadSet,
    has_shared_memo: bool,
    /// The answers `shared_reads` is about.
    shared_memo: QueryTables,
    /// The answers no card has a say in, handed from one reading to the next.
    deck_free_memo: QueryTables,
    /// The same for what plots yield, which a few cards change.
    tile_memo: QueryTables,
    empire: EmpireTerms,
    strength_reads: PolicyReadSet,
    influence_reads: PolicyReadSet,
    maintenance_reads: PolicyReadSet,
    income_reads: PolicyReadSet,
    player_income: bool,
    /// A percentage on the whole empire is running, so a card that moves a
    /// city moves the income term with it.
    empire_percent: bool,
}

// Keep the running total at three points: before districts/buildings (worked
// tiles & citizen plan), before palace (districts, buildings, wonders, works,
// pop), and full yields before pricing. Building-yield cards (Rationalism,
// Free Market, Grand Opera, Simultaneum) skip the citizen plan (`FromDistricts`);
// flat/multiplier cards skip straight to `FromPalace`; production-toward-item
// cards re-run `PriceOnly`.
struct CityReading {
    cid: u32,
    base: Option<(Yields, PolicyReadSet)>,
    after_districts: Option<(Yields, PolicyReadSet)>,
    yields: Yields,
    yield_reads: PolicyReadSet,
    terms: (f64, Option<f64>),
    price_reads: PolicyReadSet,
    /// Its Amenities over its need.
    surplus: i64,
}

/// What a card moves of the answers that the cities share.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SharedReach {
    Nothing,
    /// Only what each city is paid in Amenities, and so how the Luxuries are
    /// split. A city on the same side of every limit makes what it made.
    Amenities,
    Everything,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CityStage {
    Unchanged,
    PriceOnly,
    FromPalace,
    FromDistricts,
    Full,
}

/// Dense bitmask index over all distinct policy effect keys present across the
/// candidate cards of one review. Lets `policy_card_score_by_parts_compiled`
/// check inertness with a single bitwise AND instead of repeated
/// `BTreeSet<String>` string comparisons.
struct CandidateEffectIndex {
    bit_by_id: crate::fast_map::FastMap<u32, u32>,
    overflow_ids: Vec<u32>,
}

struct CompiledCandidate {
    card: Name,
    unknown: bool,
    /// Whether every plot yields the same with it and without.
    keeps_tiles: bool,
    mask: u128,
    overflow: Vec<u32>,
}

struct CompiledReadSet {
    opaque: bool,
    mask: u128,
    overflow: Vec<u32>,
    cards: Vec<Name>,
}

struct CompiledCityReads {
    base: Option<CompiledReadSet>,
    after_districts: Option<CompiledReadSet>,
    yield_reads: CompiledReadSet,
    price_reads: CompiledReadSet,
}

struct CompiledReadingParts {
    shared_reads: CompiledReadSet,
    /// The bits of [`Game::effects_on_amenities_alone`].
    amenity_effects: u128,
    strength_reads: CompiledReadSet,
    influence_reads: CompiledReadSet,
    maintenance_reads: CompiledReadSet,
    income_reads: CompiledReadSet,
    cities: Vec<CompiledCityReads>,
}

impl CandidateEffectIndex {
    fn build(
        rules: &crate::rules::Rules,
        candidates: &[(usize, String, Name)],
    ) -> (Self, Vec<CompiledCandidate>) {
        let mut bit_by_id: crate::fast_map::FastMap<u32, u32> = Default::default();
        let mut overflow_ids: Vec<u32> = Vec::new();
        let mut compiled = Vec::with_capacity(candidates.len());
        let on_tiles = Game::card_effect_on_tiles();
        for &(_, _, card) in candidates {
            let Some(spec) = rules.policies.get_interned(card) else {
                compiled.push(CompiledCandidate {
                    card,
                    unknown: true,
                    keeps_tiles: false,
                    mask: 0,
                    overflow: Vec::new(),
                });
                continue;
            };
            let mut mask = 0u128;
            let mut overflow = Vec::new();
            for (key, _) in spec.effects.iter_named() {
                let id = key.id();
                if let Some(&bit) = bit_by_id.get(&id) {
                    mask |= 1u128 << bit;
                } else if bit_by_id.len() < 128 {
                    let bit = bit_by_id.len() as u32;
                    bit_by_id.insert(id, bit);
                    mask |= 1u128 << bit;
                } else {
                    if !overflow_ids.contains(&id) {
                        overflow_ids.push(id);
                    }
                    if !overflow.contains(&id) {
                        overflow.push(id);
                    }
                }
            }
            compiled.push(CompiledCandidate {
                card,
                unknown: false,
                keeps_tiles: spec.effects.get_name(on_tiles).is_none(),
                mask,
                overflow,
            });
        }
        (
            Self {
                bit_by_id,
                overflow_ids,
            },
            compiled,
        )
    }

    /// The bits of those `effects` that some candidate has.
    fn bits_of(&self, effects: &[Name]) -> u128 {
        let bits = effects.iter().filter_map(|it| self.bit_by_id.get(&it.id()));
        bits.fold(0, |mask, bit| mask | 1u128 << bit)
    }

    fn compile(&self, reads: &PolicyReadSet) -> CompiledReadSet {
        if reads.is_opaque() {
            return CompiledReadSet {
                opaque: true,
                mask: 0,
                overflow: Vec::new(),
                cards: Vec::new(),
            };
        }
        let mut mask = 0u128;
        let mut overflow = Vec::new();
        for effect in reads.effects() {
            let id = effect.id();
            if let Some(&bit) = self.bit_by_id.get(&id) {
                mask |= 1u128 << bit;
            } else if !self.overflow_ids.is_empty() && self.overflow_ids.contains(&id) {
                overflow.push(id);
            }
        }
        let cards = if reads.cards().is_empty() {
            Vec::new()
        } else {
            reads.cards().iter().copied().collect()
        };
        CompiledReadSet {
            opaque: false,
            mask,
            overflow,
            cards,
        }
    }
}

impl CompiledReadSet {
    #[inline]
    fn is_inert(&self, cand: &CompiledCandidate) -> bool {
        self.is_inert_beside(cand, 0)
    }

    /// Whether `cand` moves nothing here but by the effects of the bits `but`.
    #[inline]
    fn is_inert_beside(&self, cand: &CompiledCandidate, but: u128) -> bool {
        if self.opaque || cand.unknown || (self.mask & cand.mask & !but) != 0 {
            return false;
        }
        if !self.cards.is_empty() && self.cards.contains(&cand.card) {
            return false;
        }
        if !self.overflow.is_empty() && !cand.overflow.is_empty() {
            return !cand.overflow.iter().any(|id| self.overflow.contains(id));
        }
        true
    }
}

impl CompiledCityReads {
    #[inline]
    fn stage_for(&self, cand: &CompiledCandidate) -> CityStage {
        if let Some(base) = &self.base {
            if !base.is_inert(cand) {
                return CityStage::Full;
            }
            if let Some(after_districts) = &self.after_districts {
                if !after_districts.is_inert(cand) {
                    return CityStage::FromDistricts;
                }
            }
            if !self.yield_reads.is_inert(cand) {
                return CityStage::FromPalace;
            }
        } else if !self.yield_reads.is_inert(cand) {
            return CityStage::Full;
        }
        if self.price_reads.is_inert(cand) {
            CityStage::Unchanged
        } else {
            CityStage::PriceOnly
        }
    }
}

impl CompiledReadingParts {
    fn shared_reach(&self, cand: &CompiledCandidate) -> SharedReach {
        if self.shared_reads.is_inert(cand) {
            SharedReach::Nothing
        } else if (self.shared_reads).is_inert_beside(cand, self.amenity_effects) {
            SharedReach::Amenities
        } else {
            SharedReach::Everything
        }
    }

    fn build(parts: &ReadingParts, index: &CandidateEffectIndex) -> Self {
        Self {
            shared_reads: index.compile(&parts.shared_reads),
            amenity_effects: index.bits_of(&Game::effects_on_amenities_alone()),
            strength_reads: index.compile(&parts.strength_reads),
            influence_reads: index.compile(&parts.influence_reads),
            maintenance_reads: index.compile(&parts.maintenance_reads),
            income_reads: index.compile(&parts.income_reads),
            cities: parts
                .cities
                .iter()
                .map(|city| CompiledCityReads {
                    base: city.base.as_ref().map(|(_, r)| index.compile(r)),
                    after_districts: city.after_districts.as_ref().map(|(_, r)| index.compile(r)),
                    yield_reads: index.compile(&city.yield_reads),
                    price_reads: index.compile(&city.price_reads),
                })
                .collect(),
        }
    }
}

impl CityReading {
    fn new(g: &Game, pid: usize, w: &Weights, cid: u32) -> Self {
        let _memo = g.query_memo();
        // A memo hit can hide a read made in an earlier stage. Always check
        // the stages in order and redo everything from the first hit onward.
        let (base, after_districts) = if !g.is_arena() {
            let before_districts = {
                let trace = g.trace_policy_reads(pid);
                (g.city_yields_before_districts(cid, None), trace.finish())
            };
            let before_palace = {
                let trace = g.trace_policy_reads(pid);
                (
                    g.city_yields_from_districts_to_palace(cid, before_districts.0),
                    trace.finish(),
                )
            };
            (Some(before_districts), Some(before_palace))
        } else {
            (None, None)
        };
        let (yields, yield_reads) = {
            let trace = g.trace_policy_reads(pid);
            let yields = match &after_districts {
                Some((sum, _)) => g.city_yields_from_palace(cid, *sum, true),
                None => g.city_yields(cid),
            };
            (yields, trace.finish())
        };
        let trace = g.trace_policy_reads(pid);
        let terms = price_city(g, pid, w, cid, yields);
        let price_reads = trace.finish();
        Self {
            cid,
            base,
            after_districts,
            yields,
            yield_reads,
            terms,
            price_reads,
            surplus: g.city_amenity_surplus(&g.cities[&cid]),
        }
    }

    #[cfg(test)]
    fn stage_for(&self, g: &Game, card: Name) -> CityStage {
        if let Some((_, reads)) = &self.base {
            if !reads.card_is_inert(&g.rules, card) {
                return CityStage::Full;
            }
            if let Some((_, reads)) = &self.after_districts {
                if !reads.card_is_inert(&g.rules, card) {
                    return CityStage::FromDistricts;
                }
            }
            if !self.yield_reads.card_is_inert(&g.rules, card) {
                return CityStage::FromPalace;
            }
        } else if !self.yield_reads.card_is_inert(&g.rules, card) {
            return CityStage::Full;
        }
        if self.price_reads.card_is_inert(&g.rules, card) {
            CityStage::Unchanged
        } else {
            CityStage::PriceOnly
        }
    }

    #[cfg(test)]
    fn with_card(&self, g: &Game, pid: usize, w: &Weights, card: Name) -> (f64, Option<f64>) {
        self.with_stage(g, pid, w, self.stage_for(g, card)).1
    }

    /// The city's yields with the card, and what they are worth.
    fn with_stage(
        &self,
        g: &Game,
        pid: usize,
        w: &Weights,
        stage: CityStage,
    ) -> (Yields, (f64, Option<f64>)) {
        let yields = match stage {
            CityStage::Unchanged => return (self.yields, self.terms),
            CityStage::PriceOnly => self.yields,
            CityStage::FromPalace => {
                let (before_palace, _) = self
                    .after_districts
                    .as_ref()
                    .expect("FromPalace requires after_districts");
                g.city_yields_from_palace(self.cid, *before_palace, true)
            }
            CityStage::FromDistricts => {
                let (before_districts, _) =
                    self.base.as_ref().expect("FromDistricts requires base");
                let before_palace =
                    g.city_yields_from_districts_to_palace(self.cid, *before_districts);
                g.city_yields_from_palace(self.cid, before_palace, true)
            }
            CityStage::Full => g.city_yields(self.cid),
        };
        (yields, price_city(g, pid, w, self.cid, yields))
    }
}

fn empire_terms_strength(g: &Game, pid: usize) -> f64 {
    let mut strength = 0.0;
    g.units.with_owner_ids(pid, |uids| {
        for &uid in uids {
            if let Some(unit) = g.units.get(&uid) {
                strength += g.unit_strength(unit, false) + g.unit_strength(unit, true);
            }
        }
    });
    strength
}

/// What the player is paid beside its cities: always what the percentages on
/// the whole empire add, which no city's ledger shows, and the policy income
/// when `player_income` asks for it.
fn empire_terms_income(g: &Game, pid: usize, w: &Weights, player_income: bool) -> f64 {
    price_income(g, pid, w, player_income, g.empire_percent_yields(pid))
}

/// [`empire_terms_income`] when the percentages are known to add `y`.
fn price_income(g: &Game, pid: usize, w: &Weights, player_income: bool, mut y: Yields) -> f64 {
    if player_income {
        y.add(g.player_policy_yields(pid));
    }
    w.pol_food * y.food
        + w.pol_production * y.production
        + w.pol_gold * y.gold
        + w.pol_science * y.science
        + w.pol_culture * y.culture
        + w.pol_faith * y.faith
}

fn empire_terms_traced(
    g: &Game,
    pid: usize,
    w: &Weights,
    net_maintenance: bool,
    player_income: bool,
) -> (
    EmpireTerms,
    PolicyReadSet,
    PolicyReadSet,
    PolicyReadSet,
    PolicyReadSet,
) {
    let observed = g.yield_correction(pid).map(|y| {
        w.pol_food * y.food
            + w.pol_production * y.production
            + w.pol_gold * y.gold
            + w.pol_science * y.science
            + w.pol_culture * y.culture
            + w.pol_faith * y.faith
    });
    let trace = g.trace_policy_reads(pid);
    let strength = empire_terms_strength(g, pid);
    let strength_reads = trace.finish();

    let trace = g.trace_policy_reads(pid);
    let influence = g.policy_effect(pid, crate::name!("influence_per_turn"));
    let influence_reads = trace.finish();

    let (maintenance, maintenance_reads) = if net_maintenance {
        let trace = g.trace_policy_reads(pid);
        let value = w.pol_gold * g.modeled_unit_maintenance(pid);
        (value, trace.finish())
    } else {
        (0.0, PolicyReadSet::default())
    };

    let trace = g.trace_policy_reads(pid);
    let income = empire_terms_income(g, pid, w, player_income);
    let income_reads = trace.finish();

    (
        EmpireTerms {
            observed,
            strength,
            influence,
            maintenance,
            income,
        },
        strength_reads,
        influence_reads,
        maintenance_reads,
        income_reads,
    )
}

impl ReadingParts {
    #[cfg_attr(not(test), allow(dead_code))]
    pub(super) fn new(
        g: &Game,
        pid: usize,
        w: &Weights,
        net_maintenance: bool,
        player_income: bool,
    ) -> Self {
        let probe = g.clone();
        Self::build(&probe, pid, w, net_maintenance, player_income)
    }

    /// Build `ReadingParts` on a board known to have no active outer
    /// `query_memo` and no kept-yield interference (e.g. inside
    /// `revise_policy_deck_with_bonus`'s `keeping_yields_across`, where `&mut
    /// Game` proves no `QueryMemo<'_>` is alive). Avoids cloning `Game`.
    fn build(
        probe: &Game,
        pid: usize,
        w: &Weights,
        net_maintenance: bool,
        player_income: bool,
    ) -> Self {
        let city_ids = probe.player_city_ids(pid);
        let (
            cities,
            shared_reads,
            has_shared_memo,
            shared_memo,
            deck_free_memo,
            tile_memo,
            empire,
            strength_reads,
            influence_reads,
            maintenance_reads,
            income_reads,
        ) = if !probe.is_arena() && city_ids.len() > 1 {
            let _memo = probe.query_memo();
            let (shared_reads, shared_memo) = {
                let trace = probe.trace_policy_reads(pid);
                // Pre-warm empire-shared memo entries (`lux_alloc`, `lux_names`,
                // `regional_slots`, `national_parks`, `powered`, and any per-city
                // `amenities`/`regional` entries populated by the luxury split)
                // once instead of recomputing the O(C) luxury allocation per city.
                // All that a card pays in Amenities is read here and never in a
                // city's own record, which `SharedReach::Amenities` rests on.
                for &cid in &city_ids {
                    if let Some(city) = probe.cities.get(&cid) {
                        let _ = probe.city_amenities(city);
                    }
                }
                for &cid in &city_ids {
                    if let Some(city) = probe.cities.get(&cid) {
                        let _ = probe.city_is_powered(city);
                    }
                }
                (trace.finish(), probe.copy_deck_tables())
            };
            let cities = city_ids
                .into_iter()
                .map(|cid| CityReading::new(probe, pid, w, cid))
                .collect::<Vec<_>>();
            let (empire, strength_reads, influence_reads, maintenance_reads, income_reads) =
                empire_terms_traced(probe, pid, w, net_maintenance, player_income);
            let deck_free_memo = QueryTables::default();
            probe.swap_deck_free_tables(&deck_free_memo);
            let tile_memo = QueryTables::default();
            probe.swap_tile_tables(&tile_memo);
            (
                cities,
                shared_reads,
                true,
                shared_memo,
                deck_free_memo,
                tile_memo,
                empire,
                strength_reads,
                influence_reads,
                maintenance_reads,
                income_reads,
            )
        } else {
            let cities = city_ids
                .into_iter()
                .map(|cid| CityReading::new(probe, pid, w, cid))
                .collect::<Vec<_>>();
            let (empire, strength_reads, influence_reads, maintenance_reads, income_reads) = {
                let _memo = probe.query_memo();
                empire_terms_traced(probe, pid, w, net_maintenance, player_income)
            };
            (
                cities,
                PolicyReadSet::default(),
                false,
                QueryTables::default(),
                QueryTables::default(),
                QueryTables::default(),
                empire,
                strength_reads,
                influence_reads,
                maintenance_reads,
                income_reads,
            )
        };
        let mut city_sum = 0.0;
        for city in &cities {
            let (yields, growth) = city.terms;
            city_sum += yields;
            if let Some(growth) = growth {
                city_sum += growth;
            }
        }
        ReadingParts {
            cities,
            city_sum,
            shared_reads,
            has_shared_memo,
            shared_memo,
            deck_free_memo,
            tile_memo,
            empire,
            strength_reads,
            influence_reads,
            maintenance_reads,
            income_reads,
            player_income,
            empire_percent: probe.has_empire_percent(pid),
        }
    }

    /// The reading of the unchanged deck: [`empire_reading`]'s own sum.
    pub(super) fn reading(&self, w: &Weights) -> f64 {
        self.empire.finish(w, self.city_sum)
    }

    /// Classify a candidate card against all traced parts in a single pass,
    /// filling `stages` (unless it moves everything) so `reading_with_classified`
    /// never repeats `card_is_inert` queries.
    #[allow(clippy::too_many_arguments)]
    fn reading_with_classified(
        &self,
        g: &Game,
        pid: usize,
        w: &Weights,
        shared: SharedReach,
        keeps_tiles: bool,
        any_city_affected: bool,
        needs_memo: bool,
        strength_affected: bool,
        influence_affected: bool,
        maintenance_affected: bool,
        income_affected: bool,
        stages: &[CityStage],
    ) -> f64 {
        let memo = needs_memo.then(|| g.query_memo());
        let outermost = memo.as_ref().is_some_and(|memo| memo.is_outermost());
        if outermost {
            g.swap_deck_free_tables(&self.deck_free_memo);
            if keeps_tiles {
                g.swap_tile_tables(&self.tile_memo);
            }
            if shared == SharedReach::Nothing && self.has_shared_memo {
                g.start_from_deck_tables(&self.shared_memo);
            }
        }

        // What each city makes with the card, for the percentages on the whole
        // empire, which would read every city again.
        let mut with_card: Vec<Yields> = Vec::new();
        let value = if !any_city_affected {
            self.city_sum
        } else {
            let mut sum = 0.0;
            for (index, city) in self.cities.iter().enumerate() {
                let (yields, growth) = if shared == SharedReach::Everything {
                    city_reading(g, pid, w, city.cid)
                } else {
                    let moved = shared == SharedReach::Amenities && {
                        let surplus = g.city_amenity_surplus(&g.cities[&city.cid]);
                        !g.yields_alike_at(city.surplus, surplus)
                    };
                    let stage = if moved {
                        CityStage::Full
                    } else {
                        stages[index]
                    };
                    let (made, worth) = city.with_stage(g, pid, w, stage);
                    debug_assert!(
                        shared != SharedReach::Amenities
                            || worth == city_reading(g, pid, w, city.cid),
                        "city {} reads otherwise than by its Amenities",
                        city.cid
                    );
                    if income_affected {
                        with_card.push(made);
                    }
                    worth
                };
                sum += yields;
                if let Some(growth) = growth {
                    sum += growth;
                }
            }
            sum
        };
        let empire = EmpireTerms {
            observed: self.empire.observed,
            strength: if strength_affected {
                empire_terms_strength(g, pid)
            } else {
                self.empire.strength
            },
            influence: if influence_affected {
                g.policy_effect(pid, crate::name!("influence_per_turn"))
            } else {
                self.empire.influence
            },
            maintenance: if maintenance_affected {
                w.pol_gold * g.modeled_unit_maintenance(pid)
            } else {
                self.empire.maintenance
            },
            income: if !income_affected {
                self.empire.income
            } else if shared == SharedReach::Everything {
                empire_terms_income(g, pid, w, self.player_income)
            } else {
                let handed: Vec<Yields> = if any_city_affected {
                    with_card
                } else {
                    self.cities.iter().map(|city| city.yields).collect()
                };
                let percent = g.empire_percent_of(pid, || handed.iter().copied());
                let fresh = g.empire_percent_yields(pid);
                if cfg!(debug_assertions) && percent != fresh {
                    static SEEN: std::sync::atomic::AtomicUsize =
                        std::sync::atomic::AtomicUsize::new(0);
                    let count = SEEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    eprintln!(
                        "DIAG {count} turn {} seat {pid} civ {} any {any_city_affected} shared {shared:?} outermost {outermost} deck {:?}",
                        g.turn, g.players[pid].civ, g.players[pid].policies,
                    );
                    let staged = |g: &Game, cid: u32| {
                        let ys = g.city_yields_before_districts(cid, None);
                        let ys = g.city_yields_from_districts_to_palace(cid, ys);
                        g.city_yields_from_palace(cid, ys, true)
                    };
                    let with = g.clone();
                    for (index, city) in self.cities.iter().enumerate() {
                        let cid = city.cid;
                        let now = g.city_yields(cid);
                        if now == handed[index] {
                            continue;
                        }
                        let traced = {
                            let _memo = with.query_memo();
                            let _trace = with.trace_policy_reads(pid);
                            staged(&with, cid)
                        };
                        eprintln!(
                            "DIAG  city {cid} {:?} pop {} stage {:?} kept {:.4}/{:.4} handed {:.4}/{:.4} now {:.4}/{:.4} clone {:.4} staged {:.4} traced {:.4}",
                            g.cities[&cid].name, g.cities[&cid].pop, stages.get(index),
                            city.yields.science, city.yields.culture,
                            handed[index].science, handed[index].culture, now.science, now.culture,
                            with.city_yields(cid).culture, staged(&with, cid).culture, traced.culture,
                        );
                        let told = with.diag_city_notes(cid);
                        for card in g.players[pid].policies.iter().copied() {
                            let mut other = g.clone();
                            other.players[pid].policies.remove(&card);
                            other.board_written();
                            let plain = other.city_yields(cid);
                            let by_stage = staged(&other, cid);
                            let traced = {
                                let _memo = other.query_memo();
                                let _trace = other.trace_policy_reads(pid);
                                staged(&other, cid)
                            };
                            eprintln!(
                                "DIAG   without {card}: {:.4}/{:.4} staged {:.4} traced {:.4}",
                                plain.science, plain.culture, by_stage.culture, traced.culture,
                            );
                            if plain != now {
                                let then = other.diag_city_notes(cid);
                                for line in told.iter().filter(|line| !then.contains(line)) {
                                    eprintln!("DIAG     only with it: {line}");
                                }
                                for line in then.iter().filter(|line| !told.contains(line)) {
                                    eprintln!("DIAG     only without it: {line}");
                                }
                            }
                        }
                    }
                    assert!(count < 12, "DIAG twelve seen");
                }
                price_income(g, pid, w, self.player_income, percent)
            },
        };
        if outermost {
            g.swap_deck_free_tables(&self.deck_free_memo);
            if keeps_tiles {
                g.swap_tile_tables(&self.tile_memo);
            }
        }
        empire.finish(w, value)
    }
}

/// What each of `cards` is worth to `pid`'s empire beside the deck it holds now,
/// as [`revise_policy_deck`] measures it.
pub(super) fn measured_worth(
    g: &mut Game,
    pid: usize,
    w: &Weights,
    net_maintenance: bool,
    player_income: bool,
    cards: &[Name],
) -> Vec<(Name, f64)> {
    let candidates: Vec<(usize, String, Name)> =
        cards.iter().map(|&card| (0, String::new(), card)).collect();
    g.keeping_yields_across(|g| {
        let parts = ReadingParts::build(g, pid, w, net_maintenance, player_income);
        let current = parts.reading(w);
        let (index, compiled) = CandidateEffectIndex::build(&g.rules, &candidates);
        let compiled_parts = CompiledReadingParts::build(&parts, &index);
        let mut stages = Vec::with_capacity(parts.cities.len());
        candidates
            .iter()
            .zip(&compiled)
            .map(|(candidate, compiled)| {
                let (worth, ..) = policy_card_score_by_parts_compiled(
                    g,
                    pid,
                    w,
                    candidate,
                    compiled,
                    &parts,
                    &compiled_parts,
                    current,
                    net_maintenance,
                    &mut stages,
                );
                (candidate.2, worth)
            })
            .collect()
    })
}

/// [`policy_card_score`] for a review that took [`ReadingParts`].
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(super) fn policy_card_score_by_parts(
    g: &mut Game,
    pid: usize,
    w: &Weights,
    candidate: &(usize, String, Name),
    parts: &ReadingParts,
    current_reading: f64,
    net_maintenance: bool,
) -> (f64, usize, String, Name) {
    let mut stages = Vec::new();
    policy_card_score_by_parts_buf(
        g,
        pid,
        w,
        candidate,
        parts,
        current_reading,
        net_maintenance,
        &mut stages,
    )
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
fn policy_card_score_by_parts_buf(
    g: &mut Game,
    pid: usize,
    w: &Weights,
    candidate: &(usize, String, Name),
    parts: &ReadingParts,
    current_reading: f64,
    net_maintenance: bool,
    stages: &mut Vec<CityStage>,
) -> (f64, usize, String, Name) {
    let (_, _, card) = candidate;
    let shared_inert = parts.shared_reads.card_is_inert(&g.rules, *card);
    let shared = if shared_inert {
        SharedReach::Nothing
    } else {
        SharedReach::Everything
    };
    let strength_affected = !parts.strength_reads.card_is_inert(&g.rules, *card);
    let influence_affected = !parts.influence_reads.card_is_inert(&g.rules, *card);
    let maintenance_affected =
        net_maintenance && !parts.maintenance_reads.card_is_inert(&g.rules, *card);
    let mut income_affected = !parts.income_reads.card_is_inert(&g.rules, *card);

    let mut any_city_affected = !shared_inert;
    let mut needs_memo =
        !shared_inert || strength_affected || maintenance_affected || income_affected;
    stages.clear();
    if shared_inert {
        for city in &parts.cities {
            let stage = city.stage_for(g, *card);
            if stage != CityStage::Unchanged {
                any_city_affected = true;
                if stage != CityStage::PriceOnly || w.pol_growth != 0.0 {
                    needs_memo = true;
                }
            }
            stages.push(stage);
        }
    }
    if parts.empire_percent && any_city_affected {
        income_affected = true;
        needs_memo = true;
    }

    score_classified_candidate(
        g,
        pid,
        w,
        candidate,
        parts,
        current_reading,
        shared,
        false,
        any_city_affected,
        needs_memo,
        strength_affected,
        influence_affected,
        maintenance_affected,
        income_affected,
        stages,
    )
}

#[allow(clippy::too_many_arguments)]
fn policy_card_score_by_parts_compiled(
    g: &mut Game,
    pid: usize,
    w: &Weights,
    candidate: &(usize, String, Name),
    compiled_candidate: &CompiledCandidate,
    parts: &ReadingParts,
    compiled_parts: &CompiledReadingParts,
    current_reading: f64,
    net_maintenance: bool,
    stages: &mut Vec<CityStage>,
) -> (f64, usize, String, Name) {
    let shared = compiled_parts.shared_reach(compiled_candidate);
    let strength_affected = !compiled_parts.strength_reads.is_inert(compiled_candidate);
    let influence_affected = !compiled_parts.influence_reads.is_inert(compiled_candidate);
    let maintenance_affected = net_maintenance
        && !compiled_parts
            .maintenance_reads
            .is_inert(compiled_candidate);
    let mut income_affected = !compiled_parts.income_reads.is_inert(compiled_candidate);

    let mut any_city_affected = shared != SharedReach::Nothing;
    let mut needs_memo =
        any_city_affected || strength_affected || maintenance_affected || income_affected;
    stages.clear();
    if shared != SharedReach::Everything {
        for city in &compiled_parts.cities {
            let stage = city.stage_for(compiled_candidate);
            if stage != CityStage::Unchanged {
                any_city_affected = true;
                if stage != CityStage::PriceOnly || w.pol_growth != 0.0 {
                    needs_memo = true;
                }
            }
            stages.push(stage);
        }
    }
    if parts.empire_percent && any_city_affected {
        income_affected = true;
        needs_memo = true;
    }

    score_classified_candidate(
        g,
        pid,
        w,
        candidate,
        parts,
        current_reading,
        shared,
        compiled_candidate.keeps_tiles,
        any_city_affected,
        needs_memo,
        strength_affected,
        influence_affected,
        maintenance_affected,
        income_affected,
        stages,
    )
}

#[allow(clippy::too_many_arguments)]
fn score_classified_candidate(
    g: &mut Game,
    pid: usize,
    w: &Weights,
    candidate: &(usize, String, Name),
    parts: &ReadingParts,
    current_reading: f64,
    shared: SharedReach,
    keeps_tiles: bool,
    any_city_affected: bool,
    needs_memo: bool,
    strength_affected: bool,
    influence_affected: bool,
    maintenance_affected: bool,
    income_affected: bool,
    stages: &[CityStage],
) -> (f64, usize, String, Name) {
    let (priority, slot, card) = candidate;
    let incumbent = g.players[pid].policies.contains(card);
    let (without, with) = if !any_city_affected
        && !strength_affected
        && !influence_affected
        && !maintenance_affected
        && !income_affected
    {
        (current_reading, current_reading)
    } else if incumbent {
        let without = g.with_toggled_policy(pid, *card, true, |g| {
            parts.reading_with_classified(
                g,
                pid,
                w,
                shared,
                keeps_tiles,
                any_city_affected,
                needs_memo,
                strength_affected,
                influence_affected,
                maintenance_affected,
                income_affected,
                stages,
            )
        });
        (without, current_reading)
    } else {
        let with = g.with_toggled_policy(pid, *card, false, |g| {
            parts.reading_with_classified(
                g,
                pid,
                w,
                shared,
                keeps_tiles,
                any_city_affected,
                needs_memo,
                strength_affected,
                influence_affected,
                maintenance_affected,
                income_affected,
                stages,
            )
        });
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

#[cfg(test)]
pub(super) fn revise_policy_deck(
    g: &mut Game,
    pid: usize,
    w: &Weights,
    pool: Option<&WorkPool>,
    net_maintenance: bool,
    player_income: bool,
    force_review: bool,
) {
    revise_policy_deck_with_bonus(
        g,
        pid,
        w,
        pool,
        net_maintenance,
        player_income,
        force_review,
        &|_| None,
    );
}

/// [`revise_policy_deck`] with `card_bonus`: asked once per review, after the
/// cadence gates and the scoring, it may name one card and a score to add to
/// it before the slots are assigned. `retainers-prices-the-coming-garrisons`
/// is its one caller that names a card; every other review passes `None`, and
/// a review that names none is the plain review.
#[allow(clippy::too_many_arguments)]
pub(super) fn revise_policy_deck_with_bonus(
    g: &mut Game,
    pid: usize,
    w: &Weights,
    pool: Option<&WorkPool>,
    net_maintenance: bool,
    player_income: bool,
    force_review: bool,
    card_bonus: &dyn Fn(&Game) -> Option<(Name, f64)>,
) {
    if g.policy_deck_closed(pid) {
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
    if (g.players[pid].policies.len() as i64) >= total
        && !g.turn.is_multiple_of(POLICY_REVIEW_EVERY)
        && !force_review
    {
        return;
    }
    let held: Vec<Name> = g.players[pid].policies.iter().cloned().collect();

    let mut candidates = g.available_policies(pid);
    candidates.extend(held.iter().cloned());
    candidates.sort();
    candidates.dedup();

    let no_barbarians = g.barb_pid.is_none();
    let has_pantheon = g.players[pid].pantheon.is_some();
    let rank = |card: &str| {
        if no_barbarians && card == "discipline" {
            return POLICY_PRIORITY.len() + 1;
        }
        if has_pantheon && card == "god_king" {
            return POLICY_PRIORITY.len();
        }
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
                .get(card)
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
                let (effect_index, compiled_candidates) =
                    CandidateEffectIndex::build(&g.rules, &candidates);
                let effect_index = std::sync::Arc::new(effect_index);
                let compiled_candidates = std::sync::Arc::new(compiled_candidates);
                let states = (0..active).map(|_| g.clone()).collect::<Vec<_>>();
                let weights = w.clone();
                pool.map_stateful_limited(
                    candidates.len(),
                    POLICY_SCORE_MAX_WORKERS,
                    states,
                    move |mut branch, indices| {
                        let effect_index = std::sync::Arc::clone(&effect_index);
                        let compiled_candidates = std::sync::Arc::clone(&compiled_candidates);
                        branch.keeping_yields_across(|branch| {
                            // The branch is reused for all indices claimed by this
                            // worker. Compute the compiled baseline parts once per
                            // worker before candidate mutations begin, matching the
                            // sequential path bit-for-bit.
                            let parts = ReadingParts::build(
                                branch,
                                pid,
                                &weights,
                                net_maintenance,
                                player_income,
                            );
                            let current_reading = parts.reading(&weights);
                            let compiled_parts = CompiledReadingParts::build(&parts, &effect_index);
                            let mut stages = Vec::with_capacity(parts.cities.len());
                            indices
                                .map(|index| {
                                    (
                                        index,
                                        policy_card_score_by_parts_compiled(
                                            branch,
                                            pid,
                                            &weights,
                                            &candidates[index],
                                            &compiled_candidates[index],
                                            &parts,
                                            &compiled_parts,
                                            current_reading,
                                            net_maintenance,
                                            &mut stages,
                                        ),
                                    )
                                })
                                .collect()
                        })
                    },
                )
            }
            None => g.keeping_yields_across(|g| {
                let parts = ReadingParts::build(g, pid, w, net_maintenance, player_income);
                let current_reading = parts.reading(w);
                let (effect_index, compiled_candidates) =
                    CandidateEffectIndex::build(&g.rules, &candidates);
                let compiled_parts = CompiledReadingParts::build(&parts, &effect_index);
                let mut stages = Vec::with_capacity(parts.cities.len());
                // Candidate scoring temporarily toggles one card at a time and
                // restores the deck before returning, so what was kept before
                // the review still holds once scoring finishes.
                candidates
                    .iter()
                    .zip(compiled_candidates.iter())
                    .map(|(candidate, compiled_candidate)| {
                        policy_card_score_by_parts_compiled(
                            g,
                            pid,
                            w,
                            candidate,
                            compiled_candidate,
                            &parts,
                            &compiled_parts,
                            current_reading,
                            net_maintenance,
                            &mut stages,
                        )
                    })
                    .collect()
            }),
        };

    if let Some((card, bonus)) = card_bonus(g) {
        for entry in scored.iter_mut().filter(|entry| entry.3 == card) {
            entry.0 += bonus;
        }
    }

    // `empire_reading` prices yields rather than Tourism, so an already-slotted
    // `heritage_tourism` (+100% Art/Artifact Tourism) otherwise scores 0.0 on
    // every base policy review and gets dropped only for `strategic_policies`
    // to re-slot it immediately afterwards (thrashing 50+ times a game). Keep
    // an incumbent `heritage_tourism` while housed Art and Artifacts actually
    // pay for the slot.
    let heritage = crate::name!("heritage_tourism");
    if w.pol_culture > 0.0 && held.contains(&heritage) {
        let art_tourism: f64 = g
            .housed_great_works(pid)
            .values()
            .flat_map(|kinds| kinds.iter())
            .map(|(kind, count)| {
                let each = match kind.as_str() {
                    "art" | "religious_art" => 2.0,
                    "artifact" => 3.0,
                    _ => 0.0,
                };
                each * *count as f64
            })
            .sum();
        if art_tourism >= 8.0 {
            let max_score = scored.iter().map(|entry| entry.0).fold(0.0_f64, f64::max);
            for entry in scored.iter_mut().filter(|entry| entry.3 == heritage) {
                entry.0 += max_score + art_tourism;
            }
        }
    }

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
            if (no_barbarians && card == "discipline") || (has_pantheon && card == "god_king") {
                continue;
            }
            let _ = g.apply(
                pid,
                &Action::SlotPolicy {
                    policy: Name::new(card),
                },
            );
        }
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
}

#[cfg(test)]
mod no_barbarians_policy_tests {
    use super::*;

    #[test]
    fn no_barbarians_demotes_discipline_behind_other_military_cards() {
        let mut options = crate::game::GameOptions::new(2, 24, 16, 81_201, 200, 0);
        options.barbarians = false;
        let mut g = Game::new_with(options);
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|u| g.units[u].kind == "settler")
            .unwrap();
        g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
        g.players[0].civics.insert(crate::name!("code_of_laws"));
        g.players[0]
            .civics
            .insert(crate::name!("military_tradition"));
        g.players[0].policies.clear();
        g.turn = POLICY_REVIEW_EVERY;

        let w = Weights::default();
        revise_policy_deck(&mut g, 0, &w, None, false, false, true);
        assert!(
            !g.players[0].policies.contains(&crate::name!("discipline")),
            "with barbarians off, Discipline should not beat active military cards on ties: {:?}",
            g.players[0].policies
        );
    }
}

#[cfg(test)]
mod parts_tests;

#[cfg(test)]
mod shared_memo_tests {
    use super::*;

    #[test]
    fn shared_memo_reading_parts_matches_whole_sweep_with_luxury_split_and_regional_power() {
        let mut game = Game::new_full(2, 36, 24, 91_519, 160, 0, false);
        let land: Vec<Pos> = game
            .map
            .tiles
            .iter()
            .filter(|(pos, tile)| {
                game.rules.is_passable(tile)
                    && !game.rules.is_water(tile)
                    && game.unit_ids_at(**pos).is_empty()
            })
            .map(|(pos, _)| *pos)
            .collect();
        let mut sites: Vec<Pos> = Vec::new();
        for pos in land {
            if sites.iter().all(|site| game.wdist(*site, pos) >= 4) {
                sites.push(pos);
            }
            if sites.len() == 6 {
                break;
            }
        }
        assert_eq!(sites.len(), 6);
        for site in &sites {
            game.found_city_for(0, *site, None);
        }
        let city_ids = game.player_city_ids(0);
        // Put a garrison in city 2 (not city 0) and give city 1 a Spaceport +
        // Factory + Research Lab + Stadium so luxury splitting, amenities,
        // regional effects, and spaceport power are all exercised across cities.
        game.spawn_test_unit("spearman", 0, sites[2]);
        let luxury = game
            .rules
            .resources
            .iter()
            .find(|(_, spec)| spec.class == "luxury")
            .map(|(name, _)| *name)
            .unwrap();
        let cap_pos = game.cities[&city_ids[0]].pos;
        if let Some(tile) = game.map.tiles.get_mut(&cap_pos) {
            tile.resource = Some(luxury);
        }
        let c1 = game.cities.get_mut(&city_ids[1]).unwrap();
        c1.pop = 15;
        let c1_pos = c1.pos;
        c1.districts.insert(crate::name!("campus"), c1_pos);
        c1.districts.insert(crate::name!("spaceport"), c1_pos);
        c1.districts.insert(crate::name!("industrial_zone"), c1_pos);
        c1.districts
            .insert(crate::name!("entertainment_complex"), c1_pos);
        c1.buildings.push(crate::name!("factory"));
        c1.buildings.push(crate::name!("zoo"));
        c1.buildings.push(crate::name!("stadium"));
        c1.buildings.push(crate::name!("research_lab"));
        let civics: Vec<Name> = game.rules.civics.keys().copied().collect();
        game.players[0].civics.extend(civics);
        let techs: Vec<Name> = game.rules.techs.keys().copied().collect();
        game.players[0].techs.extend(techs);
        game.players[0].government = Some("communism".to_string());
        game.players[0].policies.insert(crate::name!("retainers"));
        game.players[0]
            .policies
            .insert(crate::name!("urban_planning"));
        game.current = 0;

        let weights = Weights {
            policy_deck: PolicyDeck::Live,
            pol_growth: 0.5,
            ..Weights::default()
        };
        let mut cards = game.available_policies(0);
        cards.extend(game.players[0].policies.iter().copied());
        cards.sort();
        cards.dedup();
        assert!(cards.len() > 20);

        let (current, reads) = reading_with_policy_trace(&game, 0, &weights, true, true);
        let parts = ReadingParts::new(&game, 0, &weights, true, true);
        assert_eq!(parts.reading(&weights).to_bits(), current.to_bits());
        let candidates: Vec<(usize, String, Name)> = cards
            .iter()
            .filter_map(|card| {
                game.rules
                    .policies
                    .get_interned(*card)
                    .map(|spec| (0usize, spec.slot.clone(), *card))
            })
            .collect();
        let (effect_index, compiled_candidates) =
            CandidateEffectIndex::build(&game.rules, &candidates);
        let compiled_parts = CompiledReadingParts::build(&parts, &effect_index);
        let mut stages = Vec::with_capacity(parts.cities.len());
        // Verify FromDistricts triggers for building-yield cards on the city with
        // a Campus + Research Lab (or Theater / Commercial Hub) while matching
        // whole-sweep bits identically.
        assert_eq!(
            parts.cities[1].stage_for(&game, crate::name!("rationalism")),
            CityStage::FromDistricts
        );
        for (candidate, compiled_candidate) in candidates.iter().zip(compiled_candidates.iter()) {
            let card = candidate.2;
            assert_eq!(
                compiled_parts.shared_reads.is_inert(compiled_candidate),
                parts.shared_reads.card_is_inert(&game.rules, card),
                "shared_reads compiled mismatch for {}",
                card.as_str()
            );
            for (city, compiled_city) in parts.cities.iter().zip(compiled_parts.cities.iter()) {
                assert!(
                    compiled_city.stage_for(compiled_candidate) == city.stage_for(&game, card),
                    "stage compiled mismatch for {} on city {}",
                    card.as_str(),
                    city.cid
                );
            }
            let whole = policy_card_score(
                &mut game, 0, &weights, candidate, current, &reads, true, true,
            );
            let by_parts = policy_card_score_by_parts(
                &mut game, 0, &weights, candidate, &parts, current, true,
            );
            let compiled = policy_card_score_by_parts_compiled(
                &mut game,
                0,
                &weights,
                candidate,
                compiled_candidate,
                &parts,
                &compiled_parts,
                current,
                true,
                &mut stages,
            );
            assert_eq!(whole.0.to_bits(), by_parts.0.to_bits(), "{}", card.as_str());
            assert_eq!(whole.0.to_bits(), compiled.0.to_bits(), "{}", card.as_str());
            assert_eq!(
                (whole.1, &whole.2, whole.3),
                (by_parts.1, &by_parts.2, by_parts.3)
            );
            assert_eq!(
                (whole.1, &whole.2, whole.3),
                (compiled.1, &compiled.2, compiled.3)
            );
        }
    }

    fn place_campus_with_mountains(g: &mut Game, cid: u32, site: (i32, i32), mountains: usize) {
        g.cities
            .get_mut(&cid)
            .unwrap()
            .districts
            .insert(crate::name!("campus"), site);
        g.map.tiles.get_mut(&site).unwrap().district = Some(crate::name!("campus"));
        for (i, n) in crate::hex::neighbors(site).into_iter().enumerate() {
            if let Some(tile) = g.map.tiles.get_mut(&n) {
                tile.terrain = if i < mountains {
                    crate::name!("mountain")
                } else {
                    crate::name!("grassland")
                };
                tile.feature = None;
            }
        }
        g.board_written();
    }

    #[test]
    fn heartbeat_of_steam_outranks_to_arms_when_campus_adjacency_pays() {
        let mut g = Game::new_full(2, 32, 20, 42_016, 250, 0, false);
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
        }
        let c1 = g.found_city_for(0, crate::hex::offset_to_axial(6, 6), None);
        let c2 = g.found_city_for(0, crate::hex::offset_to_axial(14, 6), None);
        g.found_city_for(1, crate::hex::offset_to_axial(25, 10), None);
        place_campus_with_mountains(&mut g, c1, crate::hex::offset_to_axial(7, 6), 4);
        place_campus_with_mountains(&mut g, c2, crate::hex::offset_to_axial(15, 6), 4);
        g.world_era = 4;
        g.players[0].age = "golden".to_string();
        g.players[0].dedication_choices = 1;

        assert!(heartbeat_of_steam_production(&g, 0) >= 8.0);

        // At peace with >= 8 Campus adjacency Production, Heartbeat of Steam beats To Arms!.
        let mut peace = g.clone();
        choose_conquest_dedications(&mut peace, 0, DedicationChoice::Banking);
        assert!(peace.players[0].dedications.contains("heartbeat_of_steam"));

        // During a major war with 8..17 Campus adjacency Production, keep To Arms!.
        let mut war = g.clone();
        war.at_war.insert((0, 1));
        choose_conquest_dedications(&mut war, 0, DedicationChoice::Banking);
        assert!(war.players[0].dedications.contains("to_arms"));

        // Pillaging a Campus drops active production below 8, restoring To Arms!.
        let mut pillaged = g.clone();
        pillaged
            .map
            .tiles
            .get_mut(&crate::hex::offset_to_axial(7, 6))
            .unwrap()
            .pillaged = true;
        assert!(heartbeat_of_steam_production(&pillaged, 0) < 8.0);
        choose_conquest_dedications(&mut pillaged, 0, DedicationChoice::Banking);
        assert!(pillaged.players[0].dedications.contains("to_arms"));
    }
}
