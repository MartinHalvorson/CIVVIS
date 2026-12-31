//! Seating the wanted cards, and which card gives up its seat for which.
//!
//! `seat_the_wanted` goes down the list once. A card takes a free seat if there is one.
//! Otherwise `gives_way` names the cards it may replace: first the rule made for this card
//! or for the one in the seat, then the ordinary rule, that a wanted card keeps its seat and
//! an unwanted one does not, with its exceptions. Two last checks keep a card the treasury
//! cannot spare, and `least_missed_first` says which of the rest goes.

use super::deck::{Deck, Limes, Outlook};
use super::*;

/// One card asking for another's seat.
struct Claim {
    card: &'static str,
    /// Its place in the list, from 0.
    rank: usize,
    current: Name,
}

impl Claim {
    fn is_for_relief(&self) -> bool {
        matches!(self.card, "conscription" | "levee_en_masse")
    }

    fn is_for_core_science(&self) -> bool {
        matches!(self.card, "five_year_plan" | "rationalism")
    }
}

/// The government before any card moved, and what the pass notes for its log.
struct Pass {
    held_at_first: Vec<Name>,
    /// How many cards ask for a seat.
    asking: usize,
    bastions: Option<bastions::Breach>,
    /// `solvent-or-hold`: each card kept, and the first card it kept out.
    kept_solvent: BTreeMap<Name, &'static str>,
}

impl AdvancedAi {
    /// Goes down the wanted cards once, seating each that finds a free seat or a card that
    /// gives way.
    pub(super) fn seat_the_wanted(&self, g: &mut Game, now: &Outlook, deck: &mut Deck) {
        // The base deck already prices Republican Legacy against competing
        // yields. Give it one more chance after the strategic priorities, only
        // in a free wildcard or in place of a strictly narrower benefit.
        let held_at_first: Vec<Name> = g.players[now.pid].policies.iter().copied().collect();
        let legacy = crate::name!("gov_classical_republic");
        let held = held_at_first.contains(&legacy);
        let earns_legacy = (held || g.policy_available(now.pid, legacy))
            && now
                .cities
                .iter()
                .any(|cid| g.city_earns_republican_legacy(&g.cities[cid]));
        if earns_legacy && !held && !deck.cards.contains(&legacy.as_str()) {
            deck.cards.push(legacy.as_str());
        }
        self.log_the_portfolio(g, now, deck);

        let mut asking: Vec<(usize, &'static str)> =
            deck.cards.iter().copied().enumerate().collect();
        // The menu omits held cards. Let a displaced legacy try again at
        // the end, without adding it to the priorities that guide earlier
        // swaps for spies and wonders.
        if earns_legacy && held {
            asking.push((asking.len(), legacy.as_str()));
        }
        let mut ask_last = |card: &'static str| {
            asking.retain(|(_, other)| *other != card);
            asking.push((asking.len(), card));
        };
        // Inspect the final deck. Taking a military slot earlier can force
        // an ordinary priority to displace a loyalty or income card later.
        // The wartime wall response can also reinforce the city for free
        // while construction catches up. Keep it on that same switch.
        let bastions = self
            .walls_for_the_war_front
            .then(|| Self::bastions_window(g, now.pid))
            .flatten();
        if let Some(front) = &bastions {
            ask_last("bastions");
            if front.under_assault() {
                think!(self.journal(), Policies, Detail, "Bastions for {}", g.cities[&front.city].name;
                       "a visible force can take the city before another free policy change");
            } else {
                think!(self.journal(), Policies, Detail, "Bastions for {}", g.cities[&front.city].name;
                       "a visible enemy army is still beside a breached city or badly damaged walls");
            }
        }
        // Non-Domination lanes ask for the upgrade discount last (like
        // Bastions) so it never steals a Wildcard slot ahead of
        // Economic/Science/Culture multipliers; it takes only a free Military
        // slot or displaces a routine Military card.
        if let Some(card) = deck.upgrade.filter(|_| !now.for_domination) {
            ask_last(card);
        }

        let mut pass = Pass {
            held_at_first,
            asking: asking.len(),
            bastions,
            kept_solvent: BTreeMap::new(),
        };
        for claim in asking {
            self.seat_the_card(g, now, deck, &mut pass, claim);
        }
        self.fill_the_last_economic_seat(g, now, deck, &pass);
        self.log_the_cards_kept(g, now, deck, pass);
    }

    /// The portfolio itself is a decision, and the order is the whole of
    /// the reasoning behind every slot below: an observer who can see the
    /// ranking can tell a card that was skipped from one that never made
    /// the list.
    fn log_the_portfolio(&self, g: &Game, now: &Outlook, deck: &Deck) {
        if !self.journal().wants(crate::reasoning::Level::Detail) {
            return;
        }
        let list = |cards: &[&str]| {
            cards
                .iter()
                .map(|card| plain(card))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let mut held = deck.cards.clone();
        held.retain(|card| g.players[now.pid].policies.contains(&Name::new(card)));
        think!(self.journal(), Policies, Detail,
               "Policy portfolio for the {} plan", now.objective.as_str();
               "wants, in order: {}; already slotted: {}",
               list(&deck.cards),
               if held.is_empty() { "none".to_string() } else { list(&held) });
    }

    fn seat_the_card(
        &self,
        g: &mut Game,
        now: &Outlook,
        deck: &mut Deck,
        pass: &mut Pass,
        (rank, card): (usize, &'static str),
    ) {
        if card == "bastions"
            && pass.bastions.is_some()
            && Self::unpaid_army_needs_the_slot(g, now.pid)
        {
            return;
        }
        let policy = Name::new(card);
        // Recheck a displaced legacy before unslotting any donor. The
        // host may no longer offer it even though we started with it.
        if g.players[now.pid].policies.contains(&policy)
            || !g.policy_available(now.pid, policy)
            || (pass.held_at_first.contains(&policy) && card != "gov_classical_republic")
        {
            return;
        }
        if g.apply(now.pid, &Action::SlotPolicy { policy }).is_ok() {
            if let (true, Some(qualifying)) = (card == "medina_quarter", deck.medina) {
                think!(self.journal(), Policies, Decision, "Slotted medina quarter";
                       "{qualifying} housing-limited cities with 3 or more specialty \
                        districts gain +2 Housing; into a free slot");
                return;
            }
            think!(self.journal(), Policies, Decision, "Slotted {}", plain(card);
                   "priority {} of {} for the {} plan, into a free slot",
                   rank + 1, pass.asking, now.objective.as_str());
            if deck.leads_out_of_the_drain(card) {
                self.drain_card_turn.set(Some(g.turn));
            }
            return;
        }

        let claim_on = |current: Name| Claim {
            card,
            rank,
            current,
        };
        let mut replaceable: Vec<Name> = g.players[now.pid]
            .policies
            .iter()
            .copied()
            .filter(|&current| {
                self.gives_way(g, now, deck, pass, &claim_on(current))
                    && Self::policy_swap_fits(g, now.pid, &current, card)
            })
            .collect();
        self.keep_what_the_treasury_needs(g, now, deck, pass, card, &mut replaceable);
        self.least_missed_first(g, now, deck, card, &mut replaceable);
        for current in replaceable {
            let _ = g.apply(now.pid, &Action::UnslotPolicy { policy: current });
            if g.apply(now.pid, &Action::SlotPolicy { policy }).is_ok() {
                if deck.leads_out_of_the_drain(card) {
                    self.drain_card_turn.set(Some(g.turn));
                }
                self.log_the_swap(g, now, deck, pass, &claim_on(current));
                return;
            }
            // A type mismatch can make one particular swap invalid. Put
            // the old card back before trying another candidate so policy
            // reassessment can never silently empty a government.
            let _ = g.apply(now.pid, &Action::SlotPolicy { policy: current });
        }
    }

    /// Whether the card in the seat gives it up to the one that asks.
    fn gives_way(&self, g: &Game, now: &Outlook, deck: &Deck, pass: &Pass, claim: &Claim) -> bool {
        if deck.orders_stay {
            if claim.current == "religious_orders" {
                return false;
            }
            if claim.card == "religious_orders" {
                return claim.current != "simultaneum"
                    && g.rules.policies[&claim.current].slot == "economic";
            }
        }
        if Self::outearns_the_claim(now, deck, claim.card, claim.current) {
            return false;
        }
        self.rule_of_legacy_and_walls(g, now, deck, pass, claim)
            .or_else(|| self.rule_of_the_economy(g, now, deck, claim))
            .or_else(|| self.rule_of_the_upkeep(g, now, deck, claim))
            .unwrap_or_else(|| {
                !deck.protected.contains(claim.current.as_str())
                    || self.a_wanted_card_gives_way(g, now, deck, claim)
            })
    }

    /// Republican Legacy, Bastions and Limes: `None` when the claim is about none of them.
    fn rule_of_legacy_and_walls(
        &self,
        g: &Game,
        now: &Outlook,
        deck: &Deck,
        pass: &Pass,
        claim: &Claim,
    ) -> Option<bool> {
        let current = claim.current.as_str();
        // Liberalism and Insulae each give one half of the
        // legacy, in fewer cities. Both can still stack with it.
        // The slot check must have room for the wildcard.
        if claim.card == "gov_classical_republic"
            && !g.players[now.pid].counters.contains_key("exp_republic")
        {
            return Self::legacy_takes_the_seat(deck, current)
                .or(Some(matches!(current, "liberalism" | "insulae")));
        }
        if current == "gov_classical_republic" && matches!(claim.card, "liberalism" | "insulae") {
            return Some(false);
        }
        if let Some(front) = &pass.bastions {
            if current == "bastions" && !Self::unpaid_army_needs_the_slot(g, now.pid) {
                return Some(false);
            }
            if claim.card == "bastions" {
                return Some(front.can_replace(g, &claim.current, front.keep_limes(deck.limes)));
            }
        }
        let limes = deck.limes.filter(|_| claim.card == "limes")?;
        // Do not borrow a wildcard from a different lane or
        // buy the wall tempo with disbanding or lost upgrades.
        if limes == Limes::ForTheCapital && Self::native_duel_limes_can_replace(g, &claim.current) {
            return Some(true);
        }
        // The capital's window is asked for first. Where the wartime window is
        // open as well, its wider list holds too.
        let wartime = limes == Limes::InWartime
            || (self.plays_planning_rules()
                && self
                    .wartime_limes_window(g, now.pid, now.at_major_war)
                    .is_some());
        Some(
            wartime
                && Self::wartime_limes_can_replace(g, now.pid, &claim.current, now.at_major_war),
        )
    }

    /// The Economic cards that keep a seat, or take one, by a rule of their own.
    fn rule_of_the_economy(
        &self,
        g: &Game,
        now: &Outlook,
        deck: &Deck,
        claim: &Claim,
    ) -> Option<bool> {
        let current = claim.current.as_str();
        // A surplus slot can still hold Logistics. Otherwise it
        // must not take a second donor after Craftsmen kept its
        // seat, as on native t106 where that cost Retainers.
        if deck.craftsmen_stay && claim.card == "logistics" {
            return Some(false);
        }
        if deck.wartime_income.is_some() && current == "economic_union" {
            return Some(false);
        }
        // `medina-quarter-houses-the-districts`: the housing card may
        // take an ordinary Economic card's slot (wanted or not),
        // never a spared production card or a protected one.
        // `medina-spares-the-lane-multipliers`: also spares core
        // victory-lane multipliers and Amenity cards.
        if deck.medina.is_some() && claim.card == "medina_quarter" {
            return Some(
                self.medina_quarter_may_displace_for(g, now.pid, current)
                    && !deck.is_spoken_for(current),
            );
        }
        // `medina-spares-the-lane-multipliers`: a desired core
        // victory-lane multiplier or Amenity card may reclaim a
        // slot held by Medina Quarter.
        if self.lane_multiplier_reclaims_medina_quarter(claim.card, current) {
            return Some(true);
        }
        // `urban-planning-fills-the-slot`: the tail entry takes only
        // an orphaned timed economy card's slot.
        if deck.urban_planning_fills && claim.card == "urban_planning" {
            return Some(
                URBAN_PLANNING_ORPHANED_TIMED_CARDS.contains(&current)
                    && !deck.protected.contains(current),
            );
        }
        // Protection applies even when the current card is
        // absent from this strategy's ordinary portfolio.
        if deck.builder == Some(claim.card) {
            return Some(
                !deck.is_guarded(current)
                    && self.builder_window_can_replace(g, now.pid, &claim.current),
            );
        }
        None
    }

    /// The cards that pay for the army or strengthen it, and what a Science seat keeps
    /// while its core cards come in.
    fn rule_of_the_upkeep(
        &self,
        g: &Game,
        now: &Outlook,
        deck: &Deck,
        claim: &Claim,
    ) -> Option<bool> {
        let current = claim.current.as_str();
        let is_military = g.rules.policies[&claim.current].slot == "military";
        let holds_off_tourism = deck.against_tourism.contains(&current);
        let leads_the_drain = deck.leads_out_of_the_drain(claim.card);
        if deck.upkeep.funds_a_city_strike && claim.is_for_relief() {
            return Some(
                !holds_off_tourism
                    && deck.builder != Some(current)
                    && Self::may_fund_city_strike_with(g, now.pid, current),
            );
        }
        // With `policy-deck-hysteresis-2` the same holds for the
        // maintenance emergency: a wanted card's rank does not
        // otherwise let it evict a lower-ranked wanted card, and
        // live King 2026-10-03T081800Z t206-t208 kept Conscription
        // out behind Logistics (rank 21) while the treasury drained.
        // In a drain the card may also borrow a wildcard from an
        // ordinary Economic or Diplomatic card, by the drain's own
        // rule below. A Classical Republic has no military seat:
        // live Deity 2026-12-21T010720Z t92 kept Urban Planning at
        // -8.3 Gold a turn with 16 to save.
        let borrows_a_wildcard = leads_the_drain && !is_military && current != "praetorium";
        let keeps_space_cell = self.plays_planning_rules()
            && current == "integrated_space_cell"
            && deck.wants("integrated_space_cell")
            && !now.for_domination
            && now.cities.iter().any(|cid| {
                let city = &g.cities[cid];
                city.queue.iter().any(|item| match item {
                    Item::Project { project } => Game::is_space_project(project),
                    Item::District { district, .. } => g.district_family(*district) == "spaceport",
                    _ => false,
                }) || city.districts.iter().any(|(&district, &pos)| {
                    g.district_family(district) == "spaceport"
                        && g.map.get(pos).is_none_or(|tile| !tile.pillaged)
                })
            });
        if claim.is_for_relief()
            && (deck.upkeep.funds_the_upgrades
                || (self.policy_deck_hysteresis_2 && deck.upkeep.emergency))
            && !borrows_a_wildcard
        {
            // Ordinary desired military cards must not lock out
            // the cash needed by the upgrade discount itself.
            return Some(
                is_military
                    && !holds_off_tourism
                    && !(keeps_space_cell && !deck.upkeep.emergency)
                    && !matches!(
                        current,
                        "professional_army"
                            | "military_standardization"
                            | "force_modernization"
                            | "limitanei"
                            | "praetorium"
                    ),
            );
        }
        if deck.upgrade == Some(claim.card) {
            return Some(
                is_military
                    && !holds_off_tourism
                    && !keeps_space_cell
                    && !matches!(
                        current,
                        "conscription" | "levee_en_masse" | "limitanei" | "praetorium"
                    )
                    && (now.for_domination
                        || !matches!(current, "bastions" | "limes" | "retainers")),
            );
        }
        // `bankruptcy-exits-the-drain`: a drain gold card takes an
        // ordinary desired card's slot (100910Z t196-199 held
        // Merchant Confederation, about 45 Gold, behind conquest
        // cards); `solvent-or-hold` still guards amenity and upkeep
        // cards (`keep_what_the_treasury_needs`).
        if leads_the_drain
            && !deck.leads_out_of_the_drain(current)
            && !deck.is_guarded(current)
            && deck.upgrade != Some(current)
        {
            return Some(true);
        }
        // On a Science seat, Rationalism stacks with Natural
        // Philosophy and Craftsmen rather than replacing them
        // (Five-Year Plan retires both at Ideology), and neither
        // Five-Year Plan nor Rationalism should evict active
        // upkeep, Amenity, Republican Legacy, or timed
        // Settler/Builder cards merely because they sit outside
        // the static desired list.
        let does_its_work = matches!(
            current,
            "conscription"
                | "levee_en_masse"
                | "new_deal"
                | "liberalism"
                | "retainers"
                | "gov_classical_republic"
                | "colonization"
                | "expropriation"
                | "serfdom"
                | "ilkum"
        ) || (claim.card == "rationalism"
            && matches!(current, "natural_philosophy" | "craftsmen"));
        (deck.science_core
            && claim.is_for_core_science()
            && does_its_work
            && !deck.without_yield.contains(current))
        .then_some(false)
    }

    /// The exceptions to the ordinary rule: the reasons a card the plan wants gives its
    /// seat to another.
    fn a_wanted_card_gives_way(&self, g: &Game, now: &Outlook, deck: &Deck, claim: &Claim) -> bool {
        let (card, current) = (claim.card, claim.current.as_str());
        let slot = g.rules.policies[&claim.current].slot.as_str();
        // `expansion-pantheon`: the base review drops God-King
        // for Urban Planning at the second civic, and
        // `urban-planning-fills-the-slot` then protects the
        // newcomer as a wanted card. 116 of 449 live games
        // since 2026-12-12 lost the card that way short of the
        // price and founded a median 21 turns later.
        if deck.pantheon && card == "god_king" && current == "urban_planning" {
            return true;
        }
        if deck.craftsmen_stay
            && matches!(card, "craftsmen" | "master_artisans")
            && current == "logistics"
        {
            return true;
        }
        if self.religion_orders_may_displace(g, now.pid, &deck.cards, card, current)
            || self.domination_multiplier_reclaims_fallback(g, card, current, &deck.without_yield)
        {
            return true;
        }
        // Defensive cards must be able to take an occupied
        // slot, but never evict each other or a different
        // typed lane card merely to borrow wildcard capacity.
        if deck.against_tourism.contains(&card)
            && !deck.against_tourism.contains(&current)
            && slot == g.rules.policies[card].slot
        {
            return true;
        }
        // An ordinary desired card normally remains protected
        // from a policy reassessment. A live Nobel Peace
        // direct-Favor card is a timed host competition action,
        // not an ordinary deck wish, so let it take a fitting
        // wildcard seat now. The normal desired card retakes
        // that seat after the host withdraws the competition.
        if deck.nobel_favor.contains(&card) && !deck.nobel_favor.contains(&current) {
            return true;
        }
        // Past here nothing takes a seat from a card that answers a threat or a race.
        if deck.is_guarded(current) {
            return false;
        }
        // A full deck otherwise protects every wanted card,
        // even when Praetorium leads the emergency portfolio.
        // Native Russia 20261109T210123Z t132 kept Merchant
        // Confederation and missed its last free window.
        // Only this additional permission is same-type: the
        // ordinary unwanted-card fallback still works.
        if deck.loyalty
            && card == "praetorium"
            && slot == "diplomatic"
            && current != "communications_office"
            && !deck.leads_out_of_the_drain(current)
        {
            return true;
        }
        // EXPERIMENT: see `Deck::liberalism_by_coin`.
        if deck.liberalism_by_coin
            && card == "liberalism"
            && slot == "economic"
            && !matches!(current, "rationalism" | "five_year_plan")
            && !deck.leads_out_of_the_drain(current)
        {
            return true;
        }
        let ranks_after = deck.ranks_after(current, claim.rank);
        // `merchant-confederation-earns-its-slot-2`: the
        // paying card takes a diplomatic seat from a wanted
        // card the portfolio ranks after it, never from a
        // loyalty Praetorium.
        if deck.merchant_takes_a_seat
            && card == "merchant_confederation"
            && ranks_after
            && slot == "diplomatic"
            && current != "praetorium"
        {
            return true;
        }
        if deck.is_spoken_for(current) {
            return false;
        }
        // The race's Revelation takes the wildcard seat from
        // an ordinary desired card, never from a defensive or
        // emergency one.
        if deck.race == Some(card) && !deck.answers_an_emergency(current) {
            return true;
        }
        // `diplo-wonder-takes-skyscrapers`: the wonder's card
        // takes a seat from a card the portfolio ranks after
        // it, never from a defensive, emergency, race or
        // repair card.
        // `heritage-tourism-takes-the-held-art`: so does the art's (a
        // value-review card such as New Deal held 074004Z's
        // seat for seven turns).
        if (deck.wonder == Some(card) || deck.heritage == Some(card))
            && ranks_after
            && !deck.answers_an_emergency(current)
            && !(deck.liberalism_repairs && current == "liberalism")
        {
            return true;
        }
        // On a Science seat, `international_space_agency` (+5% empire Science
        // per Suzerain CS) reclaims a Diplomatic slot from lower-ranked
        // Diplomatic cards (`cryptography`, `merchant_confederation`, etc.)
        // without displacing `praetorium`, `music_censorship` (guarded above),
        // or a bankruptcy-drain card; `integrated_space_cell` (+15% Space
        // Project Production) reclaims a Military slot from routine Military
        // filler (`military_research`, `logistics`).
        if deck.science_core
            && card == "international_space_agency"
            && ranks_after
            && slot == "diplomatic"
            && current != "praetorium"
            && !deck.leads_out_of_the_drain(current)
        {
            return true;
        }
        if deck.science_core
            && card == "integrated_space_cell"
            && ranks_after
            && slot == "military"
            && matches!(current, "military_research" | "logistics")
            && !deck.leads_out_of_the_drain(current)
        {
            return true;
        }
        // On large No-Barbarians planning boards under advanced Culture defense
        // urgency (`>= 0.50` in stock GS, `>= 0.35` in faster BBG 7.5.1), let
        // `collective_activism`, `grand_opera`, `sports_media`, and
        // `aesthetics` displace only low-value routine Diplomatic/Economic
        // filler without ever touching core Science multipliers, high-value
        // Economic/Diplomatic cards (`ecommerce`, `market_economy`, `new_deal`,
        // `medina_quarter`, `economic_union`, `town_charters`, `cryptography`,
        // `merchant_confederation`), loyalty Praetorium, or bankruptcy-drain
        // cards.
        let culture_defense_floor = if g.base_ruleset.uses_bbg() {
            0.35
        } else {
            0.50
        };
        if self.large_no_barbarians_planning_game(g)
            && self.culture_defense_urgency(g, now.pid) >= culture_defense_floor
            && ranks_after
            && !deck.leads_out_of_the_drain(current)
            && !deck.answers_an_emergency(current)
        {
            if card == "collective_activism"
                && slot == "diplomatic"
                && matches!(
                    current,
                    "gunboat_diplomacy"
                        | "communications_office"
                        | "charismatic_leader"
                        | "diplomatic_league"
                        | "containment"
                )
            {
                return true;
            }
            if matches!(card, "grand_opera" | "sports_media" | "aesthetics")
                && slot == "economic"
                && matches!(
                    current,
                    "triangular_trade" | "caravansaries" | "urban_planning"
                )
            {
                return true;
            }
        }
        // Under BBG 7.5.1, Collectivization (+4 Food/+4 Prod domestic routes +
        // +4 Gold all routes in any government) may displace lower-ranked
        // trade/economic filler, and Raj (+2 all yields +1 Food/Prod on CS
        // routes) may displace routine diplomatic filler.
        if g.base_ruleset.uses_bbg()
            && self.plays_planning_rules()
            && ranks_after
            && !deck.leads_out_of_the_drain(current)
        {
            if card == "collectivization"
                && slot == "economic"
                && matches!(
                    current,
                    "ecommerce"
                        | "market_economy"
                        | "triangular_trade"
                        | "caravansaries"
                        | "urban_planning"
                )
            {
                return true;
            }
            if card == "raj"
                && slot == "diplomatic"
                && matches!(
                    current,
                    "gunboat_diplomacy"
                        | "cryptography"
                        | "charismatic_leader"
                        | "diplomatic_league"
                        | "containment"
                )
            {
                return true;
            }
            if matches!(card, "resource_management" | "military_command_center")
                && slot == "military"
                && matches!(current, "military_research" | "logistics")
            {
                return true;
            }
        }
        // Late core Science multipliers (`five_year_plan`,
        // `rationalism`) may displace a lower-ranked ordinary
        // Economic filler card (such as Ecommerce, Market
        // Economy, Triangular Trade, or a routine Public Works
        // outside a 3-turn Builder window) on a Science seat,
        // while never touching early Urban Planning, sibling
        // Science/IZ multipliers, Amenity/Housing cards,
        // upkeep cards, or active Settler/Builder cards.
        deck.science_core
            && claim.is_for_core_science()
            && ranks_after
            && slot == "economic"
            && !deck.leads_out_of_the_drain(current)
            && !matches!(
                current,
                "five_year_plan"
                    | "rationalism"
                    | "natural_philosophy"
                    | "craftsmen"
                    | "integrated_space_cell"
                    | "future_victory_science"
                    | "urban_planning"
                    | "new_deal"
                    | "liberalism"
                    | "civil_prestige"
                    | "medina_quarter"
                    | "insulae"
                    | "colonization"
                    | "expropriation"
                    | "serfdom"
                    | "ilkum"
                    | "conscription"
                    | "levee_en_masse"
                    | "limitanei"
                    | "praetorium"
            )
    }

    /// Takes the cards the treasury cannot spare back out of `replaceable`.
    fn keep_what_the_treasury_needs(
        &self,
        g: &Game,
        now: &Outlook,
        deck: &mut Deck,
        pass: &mut Pass,
        card: &'static str,
        replaceable: &mut Vec<Name>,
    ) {
        // `solvent-or-hold`: while income is not positive an amenity or
        // upkeep card gives its slot only to a card of the same kind. See
        // `advanced/solvency.rs`.
        if self.solvency_guard(g, now.pid) {
            let priced = deck.wartime_income.filter(|_| card == "economic_union");
            replaceable.retain(|current| {
                let kept =
                    self.solvency_keeps_card_priced(g, now.pid, current.as_str(), card, priced);
                if kept {
                    pass.kept_solvent.entry(*current).or_insert(card);
                }
                !kept
            });
        }
        // `policy-swap-keeps-the-army-paid`: a card stays when giving it
        // up for this one takes the projected income to zero or below,
        // counting every card given up or slotted since the turn began.
        if let Some(pay) = &deck.army_pay {
            let held = &g.players[now.pid].policies;
            replaceable.retain(|current| {
                let Some(after) = pay.keeps(held, current.as_str(), card) else {
                    return true;
                };
                deck.kept_for_the_army
                    .entry(*current)
                    .or_insert_with(|| pay.detail(current.as_str(), after, Some(card)));
                false
            });
        }
    }

    /// Orders the cards that would give way: one of the same type first, then one that
    /// yields nothing, then the oldest.
    fn least_missed_first(
        &self,
        g: &mut Game,
        now: &Outlook,
        deck: &Deck,
        card: &'static str,
        replaceable: &mut Vec<Name>,
    ) {
        let for_core_science =
            deck.science_core && matches!(card, "five_year_plan" | "rationalism");
        let for_heritage = deck.heritage == Some(card);
        PolicyRulesTable::with_rules(&g.rules, |tbl| {
            let slot = tbl.slot_of(Name::new(card), &g.rules);
            let key = |current: &Name| {
                let name = current.as_str();
                // A core Science card spares the cards that still do some good, and
                // then takes the seat the plan ranks lowest.
                let science = for_core_science.then(|| {
                    let does_some_good = matches!(
                        name,
                        "natural_philosophy"
                            | "urban_planning"
                            | "conscription"
                            | "levee_en_masse"
                            | "new_deal"
                            | "liberalism"
                            | "civil_prestige"
                            | "retainers"
                            | "gov_classical_republic"
                            | "medina_quarter"
                            | "insulae"
                    );
                    let rank = deck.cards.iter().position(|wanted| *wanted == name);
                    (
                        does_some_good,
                        std::cmp::Reverse(rank.unwrap_or(usize::MAX)),
                    )
                });
                // `heritage-tourism-takes-the-held-art`: never evict core
                // Culture/Science yield multipliers (such as Industrial-era
                // `grand_opera`, which is +200% Theater Culture in BBG) merely
                // because they belong to an earlier era than Modern/Atomic
                // filler cards like `ecommerce` or `collectivization`.
                let heritage = for_heritage.then(|| {
                    let core_multiplier = matches!(
                        name,
                        "grand_opera"
                            | "symphonies"
                            | "aesthetics"
                            | "five_year_plan"
                            | "rationalism"
                            | "natural_philosophy"
                            | "empirical_method"
                            | "master_artisans"
                            | "craftsmen"
                            | "online_communities"
                            | "satellite_broadcasts"
                            | "collective_activism"
                            | "future_victory_culture"
                            | "conscription"
                            | "levee_en_masse"
                            | "new_deal"
                            | "liberalism"
                            | "gov_classical_republic"
                    );
                    let rank = deck.cards.iter().position(|wanted| *wanted == name);
                    (
                        core_multiplier,
                        std::cmp::Reverse(rank.unwrap_or(usize::MAX)),
                    )
                });
                (
                    tbl.slot_of(*current, &g.rules) != slot,
                    !deck.without_yield.contains(name),
                    science,
                    heritage,
                    tbl.era_of(*current, &g.rules),
                    *current,
                )
            };
            replaceable.sort_by_shared(|first, second| key(first).cmp(&key(second)));
        });
        if deck.medina.is_some() && card == "medina_quarter" {
            Self::medina_quarter_weakest_first(g, &deck.cards, replaceable);
        }
        if card == "gov_classical_republic" && !deck.beside_the_legacy.is_empty() {
            Self::least_worth_first(deck, replaceable);
        }
        // `diplo-wonder-takes-skyscrapers`: the seat the deck's own
        // reading misses least, not the oldest card's.
        if deck.wonder == Some(card) {
            self.diplo_wonder_card_cheapest_first(g, now.pid, &deck.cards, replaceable);
        }
    }

    fn log_the_swap(&self, g: &Game, now: &Outlook, deck: &Deck, pass: &Pass, claim: &Claim) {
        let (card, current) = (claim.card, claim.current);
        if let Some(front) = pass
            .bastions
            .as_ref()
            .filter(|front| card == "bastions" && front.under_assault())
        {
            think!(self.journal(), Policies, Decision,
                   "Slotted bastions over {}", plain(&current);
                   "reinforce {} against the visible attack during this policy change",
                   g.cities[&front.city].name);
        } else if deck.builder == Some(card) {
            think!(self.journal(), Policies, Decision,
                   "Slotted {} over {}", plain(card), plain(&current);
                   "a Builder is almost finished; Serfdom adds two build charges");
        } else if let (true, Some(qualifying)) = (card == "medina_quarter", deck.medina) {
            think!(self.journal(), Policies, Decision,
                   "Slotted medina quarter over {}", plain(&current);
                   "{qualifying} housing-limited cities with 3 or more specialty \
                    districts gain +2 Housing; {} was the Economic card the {} \
                    plan wants least", plain(&current), now.objective.as_str());
        } else if deck.orders_stay && card == "religious_orders" {
            think!(self.journal(), Policies, Decision,
                   "Religious Orders takes the Economic seat of {}", plain(&current);
                   "religion-seat-keeps-the-orders: our spreaders have charges to use, and \
                    under this card each is worth more in a foreign city, so it stays");
        } else if self.religion_orders_may_displace(g, now.pid, &deck.cards, card, current.as_str())
        {
            think!(self.journal(), Policies, Decision,
                   "Religious Orders takes the lower-ranked Economic card {}", plain(&current);
                   "religion-seat-slots-the-orders: the founder has an Apostle in the field; \
                    use this policy window for +5 theological strength");
        } else if deck.pantheon && card == "god_king" {
            think!(self.journal(), Policies, Decision,
                   "Slotted god king over {}", plain(&current);
                   "expansion-pantheon: {:.0} Faith of the {:.0} the pantheon costs, \
                    and the card is the empire's only Faith",
                   g.players[now.pid].faith, g.pantheon_faith_cost());
        } else if deck.loyalty_is_held && card == "praetorium" {
            think!(self.journal(), Policies, Decision,
                   "Slotted praetorium over {}", plain(&current);
                   "praetorium-holds-until-loyal: the turn began with the card \
                    and a governed city is not yet Loyal");
        } else if deck.loyalty && card == "praetorium" {
            think!(self.journal(), Policies, Decision,
                   "Slotted praetorium over {}", plain(&current);
                   "a governed city has at most {LOYALTY_POLICY_TRIGGER_TURNS:.0} turns \
                    of measured Loyalty runway; use the occupied diplomatic slot \
                    for +2 Loyalty per turn");
        } else {
            think!(self.journal(), Policies, Decision,
                   "Slotted {} over {}", plain(card), plain(&current);
                   "priority {} of {} for the {} plan; {} was the oldest \
                    card the plan does not want",
                   claim.rank + 1, pass.asking, now.objective.as_str(), plain(&current));
        }
    }

    /// Dropping a Dark Age card after the base deck has run can leave a
    /// vacancy (Constantinople, t130, Collectivism). Complete a deck one
    /// card short. With multiple vacancies the base assignment still has
    /// work to do. Filling those one at a time would change the deck on
    /// every repeated strategic pass over an unchanged board.
    fn fill_the_last_economic_seat(&self, g: &mut Game, now: &Outlook, deck: &Deck, pass: &Pass) {
        let may_slot = |g: &Game, policy: Name| {
            !pass.held_at_first.contains(&policy)
                && !g.players[now.pid].policies.contains(&policy)
                && g.policy_available(now.pid, policy)
        };
        if !deck.rationalism_waits || !may_slot(g, crate::name!("rationalism")) {
            return;
        }
        let slots = g.gov_slots(now.pid);
        let capacity = slots.military + slots.economic + slots.diplomatic + slots.wildcard;
        if g.players[now.pid].policies.len() as i64 + 1 != capacity {
            return;
        }
        for candidate in crate::ai::policy_deck::POLICY_PRIORITY
            .into_iter()
            .chain(["rationalism"])
        {
            let policy = Name::new(candidate);
            if may_slot(g, policy)
                && g.rules.policies[policy].slot == "economic"
                && g.apply(now.pid, &Action::SlotPolicy { policy }).is_ok()
            {
                think!(self.journal(), Policies, Decision,
                       "Slotted {} in an open economic seat", plain(candidate);
                       "The plan left a vacancy and Rationalism has no current Science recipient.");
                return;
            }
        }
    }

    fn log_the_cards_kept(&self, g: &Game, now: &Outlook, deck: &Deck, pass: Pass) {
        for (current, card) in pass.kept_solvent {
            think!(self.journal(), Policies, Decision,
                   "Keeping {} while income is not positive", plain(&current);
                   "solvent-or-hold: {:+.1} Gold a turn; {} would have taken its slot",
                   g.players[now.pid].gold_per_turn, plain(card));
        }
        // `policy-swap-keeps-the-army-paid`: only a card the deck still holds.
        for (current, detail) in &deck.kept_for_the_army {
            if g.players[now.pid].policies.contains(current) {
                think!(self.journal(), Policies, Decision,
                       "Keeping {} while income is not positive", plain(current);
                       "{detail}");
            }
        }
    }
}
