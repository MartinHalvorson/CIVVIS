//! The policy cards the plan wants, in order, and why each is wanted.
//!
//! `strategic_policies` is one turn's review of the government: retire the cards a
//! successor has replaced, say what the plan wants (`wanted_cards`), drop what no longer
//! suits it, and seat the rest (`seats.rs`). The first card in the list has the first claim
//! on a free seat. A card in the list keeps its seat against the others unless one of the
//! reasons noted in [`Deck`] lets another take it.
//!
//! A new reason to want a card goes in the step it belongs to; if it may take a wanted
//! card's seat, note it in [`Deck`] and give it a rule in `seats.rs`.

use super::measured::Worths;
use super::*;
use crate::ai::advanced::policy_swap_keeps_the_army_paid::ArmyPay;

mod spy_time;

/// What the empire looks like to its policy cards, read once before any is chosen.
pub(super) struct Outlook {
    pub(super) pid: usize,
    /// What the plan is after this turn.
    pub(super) objective: GrandStrategy,
    pub(super) cities: Vec<u32>,
    settlers: usize,
    military: usize,
    /// How many cities the plan wants.
    city_goal: usize,
    /// The plan has the cities it wants and no Settler is on the way.
    expansion_complete: bool,
    at_war: bool,
    pub(super) at_major_war: bool,
    pub(super) for_domination: bool,
    /// A conquest with a named living target, declared or not.
    staged_conquest: bool,
    /// The Gold below which a war's upkeep is an emergency.
    recovery_reserve: f64,
}

/// Why the cards that cut the army's upkeep lead, if they do.
#[derive(Default)]
pub(super) struct UpkeepRelief {
    pub(super) emergency: bool,
    /// Four turns of income cannot pay for the upgrades a campaign needs.
    pub(super) funds_the_upgrades: bool,
    /// A walled city needs a stronger ranged unit before the empire runs a deficit.
    pub(super) funds_a_city_strike: bool,
}

/// A wall under construction that Limes should hasten.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Limes {
    /// The capital's, in a duel, through a free policy window.
    ForTheCapital,
    /// Any city's, under war or threat.
    InWartime,
}

/// The cards the plan wants, in order, and the reasons that let one take another's seat.
#[derive(Default)]
pub(super) struct Deck {
    pub(super) cards: Vec<&'static str>,
    /// The wanted cards that keep their seats against ordinary ones. A Republican Legacy
    /// wanted only for a spare seat is not among them.
    pub(super) protected: FastSet<&'static str>,
    /// Cards that would yield nothing today: the first to give up a seat.
    pub(super) without_yield: BTreeSet<String>,
    /// Rationalism is wanted, but no city would gain from it yet.
    pub(super) rationalism_waits: bool,

    /// A governed city is losing Loyalty: Praetorium.
    pub(super) loyalty: bool,
    /// Praetorium is wanted only because it has not finished its work.
    pub(super) loyalty_is_held: bool,
    pub(super) upkeep: UpkeepRelief,
    /// Liberalism would repair two short cities now.
    pub(super) liberalism_repairs: bool,
    /// God-King is what stands between the empire and its pantheon.
    pub(super) pantheon: bool,
    /// Revelation in the Prophet race or Machiavellianism in a space race.
    pub(super) race: Option<&'static str>,
    /// A wonder worth Diplomatic Victory points: Skyscrapers.
    pub(super) wonder: Option<&'static str>,
    /// Housed Art and Artifacts: Heritage Tourism.
    pub(super) heritage: Option<&'static str>,
    /// Cards that earn Favor while the Nobel Peace Prize is contested.
    pub(super) nobel_favor: Vec<&'static str>,
    /// A Builder is almost finished: the card that gives it charges.
    pub(super) builder: Option<&'static str>,
    /// Cards that hold off a rival's Tourism.
    pub(super) against_tourism: Vec<&'static str>,
    /// A Science seat: its core multipliers may take a lesser Economic card's seat.
    pub(super) science_core: bool,
    /// Craftsmen earns more than Logistics while at peace.
    pub(super) craftsmen_stay: bool,
    /// The card that cheapens the army's upgrades.
    pub(super) upgrade: Option<&'static str>,
    /// How many cities Medina Quarter would house.
    pub(super) medina: Option<usize>,
    /// What Economic Union adds, in Gold a turn, when it pays for the army.
    pub(super) wartime_income: Option<f64>,
    /// Merchant Confederation pays well enough to take a wanted card's seat.
    pub(super) merchant_takes_a_seat: bool,
    /// Urban Planning is wanted only for a seat nothing else needs.
    pub(super) urban_planning_fills: bool,
    /// Gold cards that lead the way out of a bankruptcy.
    pub(super) out_of_the_drain: Vec<&'static str>,
    pub(super) limes: Option<Limes>,
    /// Income projected against the deck the turn began with.
    pub(super) army_pay: Option<ArmyPay>,
    /// In a league game, what each seated card the plan does not name is worth, and
    /// each of the plan's own that asks for a seat. Empty in any other.
    pub(super) measured: Worths,
    /// `republican-legacy-claims-its-seat`: what Republican Legacy, each seated card and each
    /// card that asks for a seat is worth. Empty with the gene off.
    pub(super) beside_the_legacy: Worths,
    /// Religious Orders leads the deck and keeps its Economic seat.
    pub(super) orders_stay: bool,
    /// Cards kept because the army is paid with them, and the reason to log.
    pub(super) kept_for_the_army: BTreeMap<Name, String>,
}

impl Deck {
    /// Puts `card` first, wherever it stood.
    fn lead_with(&mut self, card: &'static str) {
        self.leave_out(card);
        self.cards.insert(0, card);
    }

    fn leave_out(&mut self, card: &str) {
        self.cards.retain(|wanted| *wanted != card);
    }

    /// Takes a card that would yield nothing today off the list.
    fn set_aside(&mut self, card: &str) {
        self.leave_out(card);
        self.without_yield.insert(card.to_string());
    }

    pub(super) fn wants(&self, card: &str) -> bool {
        self.cards.contains(&card)
    }

    /// Whether the plan ranks `card` after place `rank`, or does not want it.
    pub(super) fn ranks_after(&self, card: &str, rank: usize) -> bool {
        self.cards
            .iter()
            .position(|wanted| *wanted == card)
            .is_none_or(|theirs| theirs > rank)
    }

    /// Whether `card` holds off a rival's Tourism or contests the Nobel Peace Prize.
    pub(super) fn is_guarded(&self, card: &str) -> bool {
        self.against_tourism.contains(&card) || self.nobel_favor.contains(&card)
    }

    /// Whether a threat, a race or a closing window has claimed `card` this turn.
    pub(super) fn is_spoken_for(&self, card: &str) -> bool {
        self.is_guarded(card)
            || [self.upgrade, self.builder, self.race, self.wonder].contains(&Some(card))
    }

    /// Whether `card` answers a loss of Loyalty or of the army's pay.
    pub(super) fn answers_an_emergency(&self, card: &str) -> bool {
        matches!(card, "limitanei" | "praetorium")
            || (self.upkeep.emergency && matches!(card, "conscription" | "levee_en_masse"))
    }

    pub(super) fn leads_out_of_the_drain(&self, card: &str) -> bool {
        self.out_of_the_drain.contains(&card)
    }
}

/// The cards each plan wants when nothing else is going on, first choice first.
pub(super) fn plan_cards(objective: GrandStrategy) -> &'static [&'static str] {
    match objective {
        GrandStrategy::Science => &[
            "integrated_space_cell",
            "future_victory_science",
            "five_year_plan",
            "empirical_method",
            "rationalism",
            "master_artisans",
            "nobel_prize",
            "international_space_agency",
            "ecommerce",
            "market_economy",
            "new_deal",
            "levee_en_masse",
            "kolkhoz",
            "military_research",
            "cryptography",
            "future_counter_science",
        ],
        GrandStrategy::Culture => &[
            "future_victory_culture",
            "heritage_tourism",
            "satellite_broadcasts",
            "online_communities",
            "collective_activism",
            "sports_media",
            "grand_opera",
            "symphonies",
            "ecommerce",
            "new_deal",
            "gunboat_diplomacy",
            "cryptography",
            "communications_office",
            "levee_en_masse",
        ],
        GrandStrategy::Religion => &[
            "religious_orders",
            "simultaneum",
            "scripture",
            "revelation",
            "wars_of_religion",
            "collectivization",
            "new_deal",
            "ecommerce",
            "levee_en_masse",
            "gunboat_diplomacy",
            "cryptography",
            "wisselbanken",
            "raj",
        ],
        GrandStrategy::Diplomacy => &[
            "future_victory_diplomatic",
            "gunboat_diplomacy",
            "charismatic_leader",
            "raj",
            "merchant_confederation",
            "diplomatic_league",
            "containment",
            "collective_activism",
            "international_space_agency",
            "cryptography",
            "communications_office",
            "wisselbanken",
            "ecommerce",
            "new_deal",
            "levee_en_masse",
        ],
        GrandStrategy::Conquest => &[
            "future_victory_domination",
            "future_counter_domination",
            "military_first",
            "modern_drill",
            "strategic_air_force",
            "lightning_warfare",
            "battlefield_medicine",
            "total_war",
            "propaganda",
            "levee_en_masse",
            "force_modernization",
            "after_action_reports",
            "logistics",
            "five_year_plan",
            "ecommerce",
            "gunboat_diplomacy",
            "cryptography",
            "new_deal",
        ],
        GrandStrategy::Expansion => &[
            "expropriation",
            "public_works",
            "five_year_plan",
            "empirical_method",
            "master_artisans",
            "economic_union",
            "collectivization",
            "ecommerce",
            "market_economy",
            "new_deal",
            "colonial_taxes",
            "colonial_offices",
            "gunboat_diplomacy",
            "levee_en_masse",
            "kolkhoz",
            "logistics",
            "rationalism",
            "cryptography",
        ],
        GrandStrategy::Recovery => &[
            "new_deal",
            "liberalism",
            "civil_prestige",
            "collectivization",
            "five_year_plan",
            "ecommerce",
            "market_economy",
            "wisselbanken",
            "raj",
            "gunboat_diplomacy",
            "cryptography",
            "communications_office",
            "levee_en_masse",
            "logistics",
            "public_works",
        ],
    }
}

impl AdvancedAi {
    /// Reviews the government: which cards the plan wants, and which give up their seats.
    pub(in crate::ai::advanced) fn strategic_policies(
        &self,
        g: &mut Game,
        pid: usize,
        strategy: GrandStrategy,
    ) {
        if g.policy_deck_closed(pid) {
            return;
        }
        self.retire_replaced_cards(g, pid);
        let now = self.policy_outlook(g, pid, strategy);
        let mut deck = self.wanted_cards(g, &now);
        self.measure_the_league_deck(g, &now, &mut deck);
        self.measure_the_legacy(g, &now, &mut deck);
        self.drop_cards_that_no_longer_suit(g, &now, &deck);
        self.seat_the_wanted(g, &now, &mut deck);
    }

    // A successor card removes its predecessor from the policy menu.  An
    // already slotted predecessor used to survive forever, which is how
    // future governments reached the archive still running Ilkum and
    // Colonization.  Retire those cards before choosing the new portfolio.
    fn retire_replaced_cards(&self, g: &mut Game, pid: usize) {
        if g.players[pid].policies.is_empty() {
            return;
        }
        let obsolete_active: Vec<Name> = PolicyRulesTable::with_rules(&g.rules, |tbl| {
            let player = &g.players[pid];
            player
                .policies
                .iter()
                .copied()
                .filter(|&card| tbl.is_obsolete(card, &player.civics))
                .collect()
        });
        for card in obsolete_active {
            think!(self.journal(), Policies, Decision, "Retiring {}", plain(&card);
                   "a successor card has replaced it on the menu");
            let _ = g.apply(pid, &Action::UnslotPolicy { policy: card });
        }
    }

    pub(super) fn policy_outlook(&self, g: &Game, pid: usize, strategy: GrandStrategy) -> Outlook {
        let objective = self.decision_objective(strategy);
        let cities = g.player_city_ids(pid);
        let (settlers, military) = {
            let by_owner = g.units.by_owner_arc();
            let settler_name = crate::name!("settler");
            let mut settlers = 0usize;
            let mut military = 0usize;
            if let Some(uids) = by_owner.get(pid) {
                for &uid in uids {
                    let kind = g.units[&uid].kind;
                    if kind == settler_name {
                        settlers += 1;
                    } else if g.rules.units[kind].class == "military" {
                        military += 1;
                    }
                }
            }
            (settlers, military)
        };
        let city_goal = self
            .plan
            .as_ref()
            .map(|plan| plan.desired_cities)
            .unwrap_or_else(|| self.base.w.city_target.ceil().max(1.0) as usize);
        let war_mask = g.war_mask_cached(pid);
        let at_war = match war_mask {
            Some(mask) => mask != 0,
            None => g
                .at_war
                .iter()
                .any(|(first, second)| *first == pid || *second == pid),
        };
        let at_major_war = at_war && g.at_war_with_a_major(pid);
        Outlook {
            pid,
            objective,
            settlers,
            military,
            city_goal,
            expansion_complete: strategy != GrandStrategy::Expansion
                && settlers == 0
                && !cities.is_empty()
                && cities.len() >= city_goal,
            at_war,
            at_major_war,
            for_domination: self.active_victory_target(g) == Some(VictoryTarget::Domination),
            staged_conquest: objective == GrandStrategy::Conquest
                && self.plan.as_ref().is_some_and(|plan| {
                    plan.target_player.is_some_and(|target| {
                        g.players
                            .get(target)
                            .is_some_and(|player| player.alive && player.is_major())
                    })
                }),
            recovery_reserve: 100.0 + 25.0 * cities.len() as f64,
            cities,
        }
    }

    /// Everything the plan wants, in order. Most steps put a card at the front, so the
    /// later a step stands here, the stronger its claim.
    pub(super) fn wanted_cards(&self, g: &Game, now: &Outlook) -> Deck {
        let mut deck = Deck {
            cards: plan_cards(now.objective).to_vec(),
            science_core: self.active_victory_target(g) == Some(VictoryTarget::Science)
                && now.objective == GrandStrategy::Science,
            ..Deck::default()
        };
        // For the short defender-only declaration window, let military
        // production and maintenance cards displace the peaceful portfolio.
        // The helper is an exact no-op when its opt-in gene is off.
        self.prioritize_surprise_defense_policies(g, now.pid, &mut deck.cards);
        self.hold_the_loyalty(g, now, &mut deck);
        // `byzantium-plays-its-lane`: see `advanced/byzantium_plays_its_lane.rs`.
        if self.taxis_kit(g, now.pid) && now.objective == GrandStrategy::Conquest {
            deck.cards
                .splice(0..0, ["chivalry", "maneuver", "raid", "conscription"]);
        }
        self.time_the_settler_and_builder_cards(g, now, &mut deck);
        self.relieve_the_upkeep(g, now, &mut deck);
        self.keep_the_multipliers(g, now, &mut deck);
        self.repair_the_amenities(g, now, &mut deck);
        self.slot_the_held_art(g, now, &mut deck);
        self.add_the_cards_of_the_age(g, now, &mut deck);
        // Trial only (`TRIAL_PRICE` 9): the seat named `ours` wants the creators' cards
        // in its Wildcard seats, the ones that pay most points first.
        if g.trial_pays(now.pid, 9) {
            let cities_with = |family: Name| {
                now.cities
                    .iter()
                    .filter(|cid| {
                        g.cities[*cid]
                            .buildings
                            .iter()
                            .any(|building| g.building_is_family(*building, family))
                    })
                    .count() as f64
            };
            let mut pays: Vec<(f64, &'static str)> = vec![
                (
                    4.0 + 4.0 * cities_with(crate::name!("broadcast_center")),
                    "symphonies",
                ),
                (2.0 + 2.0 * cities_with(crate::name!("art_museum")), "frescoes"),
                (2.0, "literary_tradition"),
            ];
            pays.retain(|(_, card)| {
                let card = Name::new(card);
                g.players[now.pid].policies.contains(&card) || g.policy_available(now.pid, card)
            });
            pays.sort_by(|a, b| b.0.total_cmp(&a.0));
            let seats = g.gov_slots(now.pid).wildcard.max(0) as usize;
            for card in ["symphonies", "frescoes", "literary_tradition"] {
                deck.leave_out(card);
            }
            for (_, card) in pays.iter().take(seats).rev() {
                deck.lead_with(*card);
            }
        }
        self.answer_the_races(g, now, &mut deck);
        deck.builder = self.builder_charge_window_card(g, now.pid);
        if let Some(card) = deck.builder {
            deck.lead_with(card);
        }
        // Tourism defense must enter the protected set before ordinary cards
        // are considered, including when the empire targets another victory.
        deck.against_tourism = self.culture_defense_cards(g, now.pid);
        for card in deck.against_tourism.clone().into_iter().rev() {
            deck.lead_with(card);
        }
        self.set_aside_the_idle_cards(g, now, &mut deck);
        self.keep_the_craftsmen(g, now, &mut deck);
        self.cheapen_the_upgrades(g, now, &mut deck);
        self.house_the_districts(g, now, &mut deck);
        self.earn_the_gold(g, now, &mut deck);
        self.hasten_the_walls(g, now, &mut deck);
        self.keep_the_army_paid(g, now, &mut deck);
        self.protect_empire_yield_cards(g, now, &mut deck);
        deck.orders_stay = self.religion_seat_keeps_the_orders(g, now.pid);
        if deck.orders_stay {
            deck.lead_with("religious_orders");
        }
        // Trial only (`TRIAL_PRICE` 25): a Culture seat with three Holy Sites leads its
        // deck with Scripture: Faith buys its Rock Bands.
        if g.trial_pays(now.pid, 25) && now.objective == GrandStrategy::Culture {
            let scripture = crate::name!("scripture");
            let holy_sites = now
                .cities
                .iter()
                .filter(|cid| {
                    g.city_has_district_family(&g.cities[*cid], crate::name!("holy_site"))
                })
                .count();
            if holy_sites >= 3
                && (g.players[now.pid].policies.contains(&scripture)
                    || g.policy_available(now.pid, scripture))
            {
                deck.lead_with("scripture");
            }
        }
        deck.protected = deck.cards.iter().copied().collect();
        deck
    }

    fn raw_district_adjacency_total(g: &Game, cities: &[u32], family: &str) -> f64 {
        cities
            .iter()
            .filter_map(|cid| {
                let city = &g.cities[cid];
                city.districts
                    .iter()
                    .find(|(d, _)| g.district_family(**d) == family)
                    .map(|(&d, &pos)| (d, pos))
            })
            .filter(|(_, pos)| g.map.get(*pos).is_none_or(|t| !t.pillaged))
            .map(|(d, pos)| {
                g.district_adjacency_sources(d, pos)
                    .into_iter()
                    .filter(|src| src.source != "adjacency_bonus")
                    .map(|src| src.yields.production + src.yields.science)
                    .sum::<f64>()
            })
            .sum()
    }

    fn allied_or_cs_trade_routes(g: &Game, pid: usize) -> usize {
        let player = &g.players[pid];
        g.routes
            .iter()
            .filter(|route| {
                route.ends > g.turn
                    && route.owner == pid
                    && g.cities.get(&route.dest).is_some_and(|dest| {
                        g.players[dest.owner].is_city_state()
                            || player.alliances.contains_key(&dest.owner)
                    })
            })
            .count()
    }

    /// Keep earned Tier-2/3 Government Legacies (`Expansion1_Governments.xml`),
    /// Five-Year Plan, and peacetime Craftsmen in the protected portfolio ahead
    /// of routine tail filler (`gunboat_diplomacy`, `cryptography`, `logistics`,
    /// `military_research`) while staying strictly behind `levee_en_masse` and
    /// wartime military cards.
    fn protect_empire_yield_cards(&self, g: &Game, now: &Outlook, deck: &mut Deck) {
        if !self.plays_planning_rules() || self.base.minor || self.base.barb {
            return;
        }
        let player = &g.players[now.pid];
        let is_science = now.objective == GrandStrategy::Science;
        let offered = |card: &str| {
            let name = Name::new(card);
            player.policies.contains(&name) || g.policy_available(now.pid, name)
        };
        let mut core_power = Vec::new();
        if !now.cities.is_empty() && offered("gov_communism") {
            core_power.push("gov_communism");
        }
        if !is_science
            && offered("gov_democracy")
            && Self::allied_or_cs_trade_routes(g, now.pid) >= 2
        {
            core_power.push("gov_democracy");
        }
        if (now.objective == GrandStrategy::Conquest || now.at_major_war) && offered("gov_fascism")
        {
            core_power.push("gov_fascism");
        }
        if (now.objective == GrandStrategy::Religion
            || player.religion.is_some()
            || player.faith >= 200.0)
            && offered("gov_theocracy")
        {
            core_power.push("gov_theocracy");
        }
        if now.at_major_war && offered("gov_oligarchy") {
            core_power.push("gov_oligarchy");
        }
        let iz_adj = Self::raw_district_adjacency_total(g, &now.cities, "industrial_zone");
        let sci_adj = Self::raw_district_adjacency_total(g, &now.cities, "campus");
        if iz_adj + sci_adj >= 4.0 && offered("five_year_plan") {
            core_power.push("five_year_plan");
        }
        if sci_adj >= 3.0 && offered("empirical_method") {
            core_power.push("empirical_method");
        }
        if !now.at_major_war && iz_adj >= 3.0 {
            if offered("master_artisans") {
                core_power.push("master_artisans");
            } else if offered("craftsmen") {
                core_power.push("craftsmen");
            }
        }
        if offered("kolkhoz") {
            let kolkhoz_districts = now
                .cities
                .iter()
                .map(|cid| {
                    let city = &g.cities[cid];
                    usize::from(g.city_has_district_family(city, crate::name!("campus")))
                        + usize::from(
                            g.city_has_district_family(city, crate::name!("industrial_zone")),
                        )
                })
                .sum::<usize>();
            if kolkhoz_districts >= 2 {
                core_power.push("kolkhoz");
            }
        }
        // Under BBG 7.5.1, Collectivization (+4 Food, +4 Production on domestic
        // trade routes + +4 Gold on all routes) unlocks at Ideology in any
        // government (`only_under: null`), and Raj grants +2 Gold/Sci/Cul/Faith
        // and +1 Food/Prod on every City-State trade route without Suzerainty.
        // Leave `sports_media` in its existing Culture deck rank so it never
        // competes in `core_power` against Science or Tourism Economic cards.
        if g.base_ruleset.uses_bbg() {
            let domestic_routes = g
                .routes
                .iter()
                .filter(|route| {
                    route.ends > g.turn
                        && route.owner == now.pid
                        && g.cities
                            .get(&route.dest)
                            .is_some_and(|dest| dest.owner == now.pid)
                })
                .count();
            if domestic_routes >= 2
                && offered("collectivization")
                && !deck.without_yield.contains("collectivization")
            {
                deck.leave_out("collectivization");
                let at = deck
                    .cards
                    .iter()
                    .position(|card| {
                        matches!(
                            *card,
                            "ecommerce"
                                | "market_economy"
                                | "triangular_trade"
                                | "new_deal"
                                | "gunboat_diplomacy"
                                | "cryptography"
                                | "communications_office"
                                | "logistics"
                                | "military_research"
                        )
                    })
                    .unwrap_or(deck.cards.len());
                deck.cards.insert(at, "collectivization");
            }
            let cs_routes = g
                .routes
                .iter()
                .filter(|route| {
                    route.ends > g.turn
                        && route.owner == now.pid
                        && g.cities
                            .get(&route.dest)
                            .is_some_and(|dest| g.players[dest.owner].is_city_state())
                })
                .count();
            if cs_routes >= 2 && offered("raj") {
                core_power.push("raj");
            }
            // BBG `resource_management` (Military slot, Conservation) grants
            // +2 Aluminum & +2 Oil per turn once revealed (+1 per improved
            // source) AND +2 Production on every improved strategic resource.
            if offered("resource_management") {
                let improved_strategics = now
                    .cities
                    .iter()
                    .flat_map(|cid| g.cities[cid].owned_tiles.iter())
                    .filter(|&&pos| {
                        g.map.get(pos).is_some_and(|tile| {
                            !tile.pillaged
                                && tile.improvement.is_some()
                                && tile.resource.is_some_and(|res| {
                                    g.rules
                                        .resources
                                        .get_interned(res)
                                        .is_some_and(|spec| spec.class == "strategic")
                                })
                        })
                    })
                    .count();
                let oil_reveal = g
                    .rules
                    .resources
                    .get("oil")
                    .and_then(|r| r.tech.as_deref())
                    .unwrap_or("refining");
                let modern_strategic_revealed = player.techs.contains(&Name::new(oil_reveal))
                    || player.techs.contains(&crate::name!("radio"));
                if improved_strategics >= 2
                    || (modern_strategic_revealed
                        && (is_science
                            || now.at_major_war
                            || now.objective == GrandStrategy::Conquest))
                {
                    core_power.push("resource_management");
                }
            }
            // BBG `gov_autocracy` grants +1 to every yield on Gov Plaza /
            // Diplomatic Quarter & their buildings plus +1 Food & +1 Production
            // on every Monument in a city with a specialty district.
            if offered("gov_autocracy") {
                let monument = crate::name!("monument");
                let powered_monuments = now
                    .cities
                    .iter()
                    .filter(|cid| {
                        let city = &g.cities[cid];
                        city.buildings
                            .iter()
                            .any(|b| g.building_is_family(*b, monument))
                            && city
                                .districts
                                .keys()
                                .any(|d| g.rules.districts[d].specialty)
                    })
                    .count();
                if powered_monuments >= 3 {
                    core_power.push("gov_autocracy");
                }
            }
            // BBG `military_command_center` (Military slot, Mobilization)
            // grants +30% Production toward Encampments, Harbors, Aerodromes,
            // and their buildings.
            if offered("military_command_center") {
                let building_military_port =
                    now.cities
                        .iter()
                        .any(|cid| match g.cities[cid].queue.first() {
                            Some(Item::District { district, .. }) => matches!(
                                g.district_family(*district).as_str(),
                                "encampment" | "harbor" | "aerodrome"
                            ),
                            Some(Item::Building { building }) => {
                                g.rules.buildings[building].district.is_some_and(|d| {
                                    matches!(
                                        g.district_family(d).as_str(),
                                        "encampment" | "harbor" | "aerodrome"
                                    )
                                })
                            }
                            _ => false,
                        });
                if building_military_port {
                    core_power.push("military_command_center");
                }
            }
        }

        // On large No-Barbarians planning boards, when defending the Domestic
        // Tourist bar against an advanced threat (`culture_defense_urgency >=
        // 0.50` in stock GS, `>= 0.35` in faster BBG 7.5.1), slot
        // high-multiplier Culture cards into spare Diplomatic/Economic/Wildcard
        // slots strictly behind core Science multipliers and high-value
        // Economic cards (`ecommerce`, `market_economy`, `new_deal`,
        // `medina_quarter`, `economic_union`, `cryptography`), displacing only
        // routine tail filler.
        let culture_defense_floor = if g.base_ruleset.uses_bbg() {
            0.35
        } else {
            0.50
        };
        if self.large_no_barbarians_planning_game(g)
            && self.culture_defense_urgency(g, now.pid) >= culture_defense_floor
        {
            let suzerains = g
                .players
                .iter()
                .filter(|other| {
                    other.alive && other.is_city_state() && g.suzerain_of(other.id) == Some(now.pid)
                })
                .count();
            if suzerains >= 1 && offered("collective_activism") {
                core_power.push("collective_activism");
            }
            let theater_cities = now
                .cities
                .iter()
                .filter(|cid| {
                    g.city_has_district_family(&g.cities[cid], crate::name!("theater_square"))
                })
                .count();
            let min_theaters = if g.base_ruleset.uses_bbg() { 1 } else { 2 };
            let mut defense_econ = Vec::new();
            if theater_cities >= min_theaters && offered("grand_opera") {
                defense_econ.push("grand_opera");
            }
            if theater_cities >= min_theaters {
                if offered("sports_media") {
                    defense_econ.push("sports_media");
                } else if offered("aesthetics") {
                    defense_econ.push("aesthetics");
                }
            }
            defense_econ.retain(|card| !deck.wants(card) && !deck.without_yield.contains(*card));
            if !defense_econ.is_empty() {
                let at = deck
                    .cards
                    .iter()
                    .position(|card| {
                        matches!(
                            *card,
                            "triangular_trade"
                                | "caravansaries"
                                | "urban_planning"
                                | "gunboat_diplomacy"
                                | "communications_office"
                                | "wars_of_religion"
                                | "logistics"
                                | "military_research"
                        )
                    })
                    .unwrap_or(deck.cards.len());
                deck.cards.splice(at..at, defense_econ);
            }
        }

        core_power.retain(|card| !deck.wants(card) && !deck.without_yield.contains(*card));
        if core_power.is_empty() {
            return;
        }
        let at = deck
            .cards
            .iter()
            .position(|card| {
                matches!(
                    *card,
                    "gunboat_diplomacy"
                        | "cryptography"
                        | "communications_office"
                        | "wars_of_religion"
                        | "logistics"
                        | "military_research"
                        | "charismatic_leader"
                        | "diplomatic_league"
                        | "containment"
                )
            })
            .unwrap_or(deck.cards.len());
        deck.cards.splice(at..at, core_power);
    }

    fn hold_the_loyalty(&self, g: &Game, now: &Outlook, deck: &mut Deck) {
        // ★★★★★ CITIES BLEEDING LOYALTY HAD ONE LEVER AND NO POLICY RESPONSE.
        //
        // `loyalty_emergency` reads the RATE (that is what #981 fixed). The
        // inherited governor pass can move one established Governor, while the
        // live policy response here can add a small Loyalty buffer when that
        // move cannot reach an already governed city.
        //
        // Measured over 117 city losses in 91 runs: **47 were revolts**, and they died
        // at loyalty 0.1-1.9 carrying -13 to -22 a turn. The warning is long and
        // nothing spends it:
        //
        // ```text
        //   turns loyalty_per_turn was NEGATIVE before the loss   median 13, max 39
        //   turns from loyalty crossing 50 to the loss            median  8
        // ```
        //
        // Five policy cards carry loyalty effects and every one is already honoured by
        // `Game::city_loyalty_per_turn`. **Across those 91 runs only COLONIAL_OFFICES
        // was ever slotted, in 5 of them; the remaining direct loyalty cards were
        // absent from the ordinary deck** — including `limitanei`, which needs only
        // `early_empire`, an ancient civic reached in essentially every game, and
        // sits in a MILITARY slot nothing competes for. The live emergency arm now
        // names `praetorium` when a governed city has a short measured runway.
        //
        // ★ This is also what makes a garrison worth anything. Garrisoning has measured
        // null as a military mechanism (~2pp, parity), but with Limitanei slotted the
        // same unit is +2 loyalty a turn in the city it stands in — the same action
        // priced on the axis that actually loses us cities.
        //
        // Ranked ahead of the plan's ordinary cards because a revolt is unrecoverable
        // and a yield card is not.
        //
        // A Governor already in a city is the one place where Praetorium's
        // effect can apply. Put it ahead of the ordinary victory portfolio
        // only for a live, measured decline with a short runway; a healthy
        // governed city must not trade away a lane card for a merely
        // hypothetical loyalty benefit.
        // `praetorium-holds-until-loyal`: a held card keeps its seat while a
        // governed city is still short of Loyal. False with the gene off.
        let running_out = self.loyalty_policy_needed(g, now.pid);
        deck.loyalty_is_held = !running_out && self.praetorium_keeps_its_seat(g, now.pid);
        deck.loyalty = running_out || deck.loyalty_is_held;
        if deck.loyalty {
            deck.lead_with("praetorium");
        }
        // `bleeding-capital-loyalty`: Limitanei's +2 with the garrison while a
        // captured original capital bleeds. See `one_war::bleeding_capital`.
        if self.bleeding_capital_loyalty && self.bleeding_capital(g, now.pid).is_some() {
            deck.lead_with("limitanei");
        }
    }

    // Time live economic slots to what their cities are producing. Static
    // victory portfolios begin with late cards, so Science used to replace
    // Colonization and Ilkum while actively building their units. Policy
    // selection also precedes production, which makes the city-plan gap
    // the signal for pre-slotting Colonization this turn.
    // The rapid-expansion gene needs the same timely Settler card as the
    // wide-map plan: its opening target is intentionally active before
    // the normal map-capacity treatment would turn this portfolio arm
    // on.  Without it, the gene starts its second wave at the full price
    // even after Early Empire unlocks Colonization.
    // `expansion-scales-with-difficulty` needs the same timely Settler
    // card for the same reason: its target is deliberately active before
    // the map-capacity treatment would arm this portfolio arm.
    fn time_the_settler_and_builder_cards(&self, g: &Game, now: &Outlook, deck: &mut Deck) {
        if !(self.wide_map_capacity
            || self.rapid_city_expansion_2
            || self.expansion_scales_with_difficulty)
        {
            return;
        }
        let city_ids = &now.cities;
        let training = |kind: &str| {
            city_ids.iter().any(|city| {
                matches!(
                    g.cities[city].queue.first(),
                    Some(Item::Unit { unit }) if unit == kind
                )
            })
        };
        let expansion_active = training("settler")
            || (!self.settler_card_needs_a_settler
                && city_ids.len() + now.settlers < now.city_goal);
        // `colonization-earns-its-slot`: an expansion phase with no
        // Settler worth half Urban Planning's yield in production leaves
        // the slot to Urban Planning this turn.
        let expansion_active = expansion_active
            && !((self.colonization_earns_its_slot || self.colonization_earns_its_slot_2)
                && Self::urban_planning_outearns_colonization(g, now.pid, city_ids));
        // Version 2: and a queued Builder only for a charge card or an
        // Ilkum that out-produces Urban Planning.
        let builder_queued = training("builder")
            && !(self.colonization_earns_its_slot_2
                && Self::urban_planning_outearns_builder_cards(g, now.pid, city_ids));
        if !expansion_active && !builder_queued {
            return;
        }
        const TIMED_ECONOMY: [&str; 6] = [
            "expropriation",
            "colonization",
            "public_works",
            "serfdom",
            "ilkum",
            "urban_planning",
        ];
        deck.cards.retain(|card| !TIMED_ECONOMY.contains(card));
        let mut timed = Vec::new();
        if expansion_active {
            timed.extend(["expropriation", "colonization"]);
        }
        if builder_queued {
            timed.extend(["public_works", "serfdom", "ilkum"]);
        }
        let committed_slots = usize::from(expansion_active) + usize::from(builder_queued);
        if g.gov_slots(now.pid).economic.max(0) as usize > committed_slots {
            timed.push("urban_planning");
        }
        // On a Science seat, keep Five-Year Plan (and paying
        // Rationalism) ahead of routine queued Builder cards
        // (`builder_window_card` still claims rank 0 when a Builder
        // finishes within 3 turns, and active Settler cards stay ahead
        // of both).
        if now.objective == GrandStrategy::Science {
            let usable = |card: &str| {
                let card = Name::new(card);
                g.players[now.pid].policies.contains(&card) || g.policy_available(now.pid, card)
            };
            let mut core = Vec::new();
            if deck.wants("five_year_plan") && usable("five_year_plan") {
                core.push("five_year_plan");
            }
            if deck.wants("rationalism")
                && usable("rationalism")
                && city_ids
                    .iter()
                    .any(|cid| g.city_qualifies_for_rationalism(&g.cities[cid]))
            {
                core.push("rationalism");
            }
            deck.cards.retain(|card| !core.contains(card));
            let at = if expansion_active { 2 } else { 0 };
            timed.splice(at..at, core);
        } else if self.plays_planning_rules()
            && now.objective == GrandStrategy::Religion
            && g.players[now.pid].religion.is_some()
        {
            // Keep a founded Religion seat's Faith multipliers (`simultaneum`,
            // `scripture`) ahead of routine queued Builder / Urban Planning
            // cards so queuing a Builder never pushes +200% BBG Simultaneum
            // behind Religious Orders or generic Science/Builder filler
            // (`builder_window_card` still claims rank 0 when a Builder
            // finishes within 3 turns, and active Settler cards stay ahead).
            let usable = |card: &str| {
                let card = Name::new(card);
                g.players[now.pid].policies.contains(&card) || g.policy_available(now.pid, card)
            };
            let has_holy_site = city_ids
                .iter()
                .any(|cid| g.city_has_district_family(&g.cities[cid], crate::name!("holy_site")));
            let has_holy_site_building = city_ids.iter().any(|cid| {
                g.cities[cid].buildings.iter().any(|b| {
                    g.rules.buildings[b]
                        .district
                        .is_some_and(|d| g.district_family(d) == "holy_site")
                })
            });
            let mut core = Vec::new();
            if deck.wants("simultaneum") && usable("simultaneum") && has_holy_site_building {
                core.push("simultaneum");
            }
            if deck.wants("scripture") && usable("scripture") && has_holy_site {
                core.push("scripture");
            }
            deck.cards.retain(|card| !core.contains(card));
            let at = if expansion_active { 2 } else { 0 };
            timed.splice(at..at, core);
        }
        deck.cards.splice(0..0, timed);
    }

    fn relieve_the_upkeep(&self, g: &Game, now: &Outlook, deck: &mut Deck) {
        // A zero treasury turns a negative cash flow into an immediate
        // empire-wide Amenity penalty before recovery production can finish a
        // Commercial Hub. The live war governor already knows it must keep
        // the defending force, so use the current maintenance discount before
        // asking that force to carry another turn of bankruptcy.
        //
        // This must also happen while a confirmed Conquest campaign is still
        // staging. On the live Rome board, the counter-leader plan held 85
        // Gold at -59 per turn before it declared: waiting for the declaration
        // (or for Gold to reach exactly zero) let the maintenance bill consume
        // its entire emergency reserve first. The same `100 + 25/city`
        // runway that diverts production into recovery is the relevant bound
        // here. An ordinary peaceful deficit still keeps its normal policy
        // portfolio; only a major war or a named Conquest target may trade a
        // military card for solvency.
        //
        // `levee_en_masse` is deliberately listed first: its civic retires
        // `conscription`, so the pass takes the strongest available
        // version without a second card-selection path.
        //
        // Explicit domination already shares the production recovery guard.
        // Its army needs the same maintenance relief even when the optional
        // war-economy flag is off (native 085522, available Conscription).
        let player = &g.players[now.pid];
        let campaign = now.at_major_war || now.staged_conquest;
        // Positive income may be the discount's own effect. Keep it while
        // rebuilding the reserve instead of immediately restoring the bill.
        let retained_domination_relief =
            now.for_domination && self.maintenance_relief_held(g, now.pid);
        // A discounted upgrade still needs cash. Give a named offensive
        // upkeep relief when four turns of income cannot fund its cohort.
        let funds_the_upgrades =
            now.for_domination && campaign && self.domination_upgrade_funding_shortfall(g, now.pid);
        let bankruptcy = (self.war_economy || now.for_domination)
            && campaign
            && now.military > 0
            && (player.gold < now.recovery_reserve
                || (now.for_domination && self.relief_outruns_income(g, now.pid, now.military)))
            && (player.gold_per_turn < -0.5 || retained_domination_relief);
        let emergency = bankruptcy || funds_the_upgrades;
        // A walled city can need the first stronger ranged unit before
        // the empire runs a deficit. Keep the existing emergencies first.
        // Bastions may still be waiting for its slot later in this pass.
        let funds_a_city_strike = !emergency
            && self.city_strike_needs_income(g, now.pid)
            && (!self.walls_for_the_war_front || Self::bastions_window(g, now.pid).is_none());
        deck.upkeep = UpkeepRelief {
            emergency: emergency || funds_a_city_strike,
            funds_the_upgrades,
            funds_a_city_strike,
        };
        if deck.upkeep.emergency {
            deck.lead_with("conscription");
            deck.lead_with("levee_en_masse");
        }
    }

    fn keep_the_multipliers(&self, g: &Game, now: &Outlook, deck: &mut Deck) {
        if self.victory_planning
            && now.objective == GrandStrategy::Conquest
            && now.military >= now.cities.len().max(1).saturating_mul(2)
        {
            // Military and economic cards mostly use different typed slots. Once the
            // field army has reached the same two-per-city ceiling as production,
            // promote the science/culture multipliers which keep that army current.
            // This preserves the conquest plan and all of its tactical behavior; it
            // only prevents a winning war from freezing the civic economy forever.
            const WARTIME_ECONOMY: [&str; 6] = [
                "rationalism",
                "grand_opera",
                "five_year_plan",
                "aesthetics",
                "empirical_method",
                "natural_philosophy",
            ];
            deck.cards.retain(|card| !WARTIME_ECONOMY.contains(card));
            deck.cards.splice(0..0, WARTIME_ECONOMY);
        }
        // The deck has the same lane-keyed shape as every other science term.
        // Counted over the lists in `plan_cards`, the Campus multipliers appear in
        // exactly two: Science and Expansion. **The Religion and Culture decks
        // contain no science card at all** — and the deployment genome is
        // `adv-religious`, so in the live game Rationalism and Natural
        // Philosophy are unreachable unless a Conquest army happens to saturate
        // and trigger `WARTIME_ECONOMY` above. That is exactly what the two
        // recorded runs show: the religion-heavy `civvis-20260803T005930Z`
        // finished with all three science cards *available and unslotted*,
        // while `civvis-20260802T220818Z` had Rationalism and Natural
        // Philosophy in and reached 60.9 science against the other's 12.3.
        //
        // Natural Philosophy (and BBG's Empirical Method) boosts adjacency.
        // Rationalism needs a building in a qualifying city. Check that before
        // protecting its slot below. Inserted after the lane's own leading cards
        // rather than in front of them: a Religion empire keeps its opening, and
        // picks these up with a slot it would otherwise fill from the tail of its
        // list.
        if self.research_economy {
            const RESEARCH_MULTIPLIERS: [&str; 3] =
                ["rationalism", "empirical_method", "natural_philosophy"];
            if now.has_a_campus(g) {
                deck.cards
                    .retain(|card| !RESEARCH_MULTIPLIERS.contains(card));
                let at = deck.cards.len().min(RESEARCH_DECK_INSERT);
                deck.cards.splice(at..at, RESEARCH_MULTIPLIERS);
                let wants_five_year = self.plays_planning_rules()
                    && (now.objective == GrandStrategy::Religion
                        || (now.objective == GrandStrategy::Culture
                            && !self.culture_releases_science_claims(g, now.pid)));
                if wants_five_year && !deck.wants("five_year_plan") {
                    let after = (at + RESEARCH_MULTIPLIERS.len()).min(deck.cards.len());
                    deck.cards.insert(after, "five_year_plan");
                }
            }
        }
    }

    fn repair_the_amenities(&self, g: &Game, now: &Outlook, deck: &mut Deck) {
        // A host-observed Amenity deficit is an immediate yield loss, but a
        // repair district needs several turns before it changes that fact. If
        // Liberalism can help at least two already-developed cities, use the
        // one card that repairs both now. `Deck::protected` intentionally
        // protects every ordinary desired card from replacement, so merely
        // inserting Liberalism would leave a currently slotted Aesthetics
        // untouched. Demote that narrow, same-slot culture-adjacency donor
        // explicitly; Grand Opera and expansion's Expropriation stay wanted.
        //
        // This shares the live-only crisis arm with the concrete repair chain:
        // normal and frozen controller decks return before reading city
        // Amenities at all.
        // Luxury allocation is empire-wide: one memo scope per sweep, or each
        // city's surplus allocates the whole empire again.
        deck.liberalism_repairs = self.amenity_project_preemption_on() && {
            let _memo = g.query_memo();
            let min_districts = if g
                .rules
                .policies
                .get("liberalism")
                .is_some_and(|spec| spec.effects.contains_key("amenity_at_1_district"))
            {
                1
            } else {
                2
            };
            now.cities
                .iter()
                .filter(|cid| {
                    let city = &g.cities[cid];
                    g.city_has_active_specialty_districts(city, min_districts)
                        && g.city_amenity_surplus(city) < self.liberalism_repair_bar(g, now.pid)
                })
                .take(2)
                .count()
                >= 2
        };
        if deck.liberalism_repairs {
            deck.leave_out("aesthetics");
            deck.lead_with("liberalism");
        }
        // `retainers-leads-an-amenity-crisis`: Retainers leads while it would
        // repair three or more short cities, behind the loyalty and upkeep
        // emergency cards. No change with the gene off. See
        // `advanced/retainers_leads_an_amenity_crisis.rs`.
        self.retainers_lead_the_crisis(g, now.pid, now.at_major_war, &mut deck.cards);
        // `culture-keeps-its-aesthetics`: read after the Liberalism repair so
        // the demotion above cannot unslot it on a Culture target. See
        // `advanced/culture_aesthetics.rs`.
        if self.culture_aesthetics_leads(g, &now.cities) {
            let slots = g.gov_slots(now.pid);
            let spare_science_slot = self.plays_planning_rules()
                && slots.economic + slots.wildcard >= 3
                && !self.culture_releases_science_claims(g, now.pid);
            if !spare_science_slot {
                deck.leave_out("empirical_method");
                deck.leave_out("natural_philosophy");
            }
            deck.lead_with("aesthetics");
        }
    }

    /// `heritage-tourism-takes-the-held-art`: Heritage Tourism first while
    /// our housed Art and Artifacts make it pay; it may take the seat of a
    /// wanted card ranked after it. `None` with the gene off.
    /// See `advanced/heritage_tourism_takes_the_held_art.rs`.
    fn slot_the_held_art(&self, g: &Game, now: &Outlook, deck: &mut Deck) {
        deck.heritage = self.heritage_tourism_card(g, now.pid);
        if let Some(card) = deck.heritage {
            deck.lead_with(card);
        }
    }

    /// The cards that suit only this moment go first: a Dark Age bargain while its price
    /// is not felt, and God-King until the pantheon is paid for.
    fn add_the_cards_of_the_age(&self, g: &Game, now: &Outlook, deck: &mut Deck) {
        let offered = |card: &str| {
            g.rules
                .policies
                .get(card)
                .is_some_and(|spec| spec.offered(&g.players[now.pid].age, g.world_era))
        };
        let mut timely = Vec::new();
        match now.objective {
            GrandStrategy::Science
                if offered("monasticism")
                    && !(self.large_no_barbarians_planning_game(g)
                        && self.culture_defense_urgency(g, now.pid) > 0.0) =>
            {
                let holy_site_cities = now
                    .cities
                    .iter()
                    .filter(|city| {
                        g.city_has_district_family(&g.cities[city], crate::name!("holy_site"))
                    })
                    .count();
                if holy_site_cities * 2 >= now.cities.len().max(1) {
                    timely.push("monasticism");
                }
            }
            GrandStrategy::Religion if g.players[now.pid].religion.is_some() => {
                let keep_inquisition = if self.plays_planning_rules() {
                    let own = g.players[now.pid].religion.as_deref();
                    let has_own_city = now
                        .cities
                        .iter()
                        .any(|cid| g.city_religion(&g.cities[cid]) == own);
                    let launched = g.players[now.pid]
                        .counters
                        .get("inquisition")
                        .copied()
                        .unwrap_or(0)
                        > 0;
                    let has_apostle = g.units.values().any(|u| {
                        u.owner == now.pid
                            && u.kind == "apostle"
                            && u.charges > 0
                            && u.religion.as_deref() == own
                    });
                    // A quarter of all Science is the price of one launch
                    // that keeps its Apostle, and only a threat calls for it.
                    has_own_city && !launched && has_apostle && self.rival_faith_at_home(g, now.pid)
                } else {
                    true
                };
                if keep_inquisition {
                    timely.push("inquisition");
                }
            }
            GrandStrategy::Conquest if now.at_war && offered("elite_forces") => {
                let player = &g.players[now.pid];
                let price = if player.policies.contains(&crate::name!("elite_forces")) {
                    0.0
                } else {
                    now.military as f64 * 2.0
                };
                if player.gold_per_turn >= price + 5.0 {
                    timely.push("elite_forces");
                }
            }
            _ => {}
        }
        if now.expansion_complete
            && matches!(
                now.objective,
                GrandStrategy::Science
                    | GrandStrategy::Culture
                    | GrandStrategy::Diplomacy
                    | GrandStrategy::Recovery
            )
        {
            timely.push("isolationism");
        }
        if matches!(
            now.objective,
            GrandStrategy::Science
                | GrandStrategy::Culture
                | GrandStrategy::Expansion
                | GrandStrategy::Recovery
        ) && offered("robber_barons")
            && now.robber_barons_pay(g)
        {
            timely.push("robber_barons");
        }
        deck.cards.splice(0..0, timely);
        // ★★★★ THE FAITH THAT BUYS THE PANTHEON COMES FROM ONE CARD, AND THE
        // PLAN THREW IT AWAY. See `expansion_pantheon`: God-King is the live
        // seat's only early Faith, the portfolio swapped it out at the first
        // civic after Code of Laws, and the pantheon — a free Settler under
        // Religious Settlements — landed at median t22 and as late as t108.
        // Wanted first, so `Deck::protected` keeps it slotted through the
        // civic swap; it leaves the list the turn the pantheon is founded and
        // the slot goes to Colonization exactly as before.
        deck.pantheon = self.expansion_pantheon && self.pantheon_faith_card_pays(g, now.pid);
        if deck.pantheon {
            deck.lead_with("god_king");
        }
        deck.cards.retain(|card| offered(card));
    }

    fn answer_the_races(&self, g: &Game, now: &Outlook, deck: &mut Deck) {
        // `prophet-race-earns-its-points`: Revelation's +2 Prophet points a
        // turn while the race has a Prophet for this seat. The deck prices a
        // Great Person card at zero, so it never took the wildcard on its own
        // (game 110504: on offer t40-t55, never slotted). Ahead of the lane's
        // portfolio, behind the emergency cards spliced in below; once the
        // race is won or closed it leaves the list and the slot goes back.
        deck.race = self
            .race_wants_revelation(g, now.pid)
            .then_some("revelation")
            .or_else(|| self.spy_time_card(g, now));
        if let Some(card) = deck.race {
            deck.lead_with(card);
        }
        // `diplo-wonder-takes-skyscrapers`: Skyscrapers first while a city
        // builds a wonder worth Diplomatic Victory points. `None` with the
        // gene off. See `advanced/diplo_wonder_takes_skyscrapers.rs`.
        deck.wonder = self.diplo_wonder_card(g, now.pid);
        if let Some(card) = deck.wonder {
            deck.lead_with(card);
        }
        // Nobel Peace scores the Favor this seat generates while its host
        // clock is live. A policy can be slotted now and starts that stream on
        // the following turn, so price ordinary direct-Favor cards against the
        // same deadline as a timely building or suzerainty.  Keep Dark Age
        // bargains such as Disinformation Campaign out: their Broadcast Center
        // rate comes with an empire-wide Science/Culture cost and is not a
        // free contest score.
        if g.host_competition(now.pid, "EMERGENCY_NOBEL_PRIZE_PEACE")
            .is_some()
        {
            let mut scored: Vec<(&str, f64)> = PolicyRulesTable::with_rules(&g.rules, |tbl| {
                tbl.direct_favor_policies
                    .iter()
                    .filter_map(|&(name, favor_per_turn)| {
                        (self.nobel_peace_favor_score_value(g, now.pid, favor_per_turn, 0.0)
                            > f64::EPSILON)
                            .then_some((name.as_str(), favor_per_turn))
                    })
                    .collect()
            });
            scored.sort_by_shared(|left, right| {
                right.1.total_cmp(&left.1).then_with(|| left.0.cmp(right.0))
            });
            for &(card, _) in scored.iter().rev() {
                deck.lead_with(card);
            }
            deck.nobel_favor = scored.into_iter().map(|(card, _)| card).collect();
        }
    }

    /// Takes the cards that would yield nothing today off the list, so that a card which
    /// pays gets the seat.
    fn set_aside_the_idle_cards(&self, g: &Game, now: &Outlook, deck: &mut Deck) {
        deck.without_yield =
            self.domination_productive_policy_fallbacks(g, now.pid, &mut deck.cards);
        // A plan can otherwise override the base deck's measured yields and
        // spend a policy window on zero Science. Domination already prices
        // these cards above. Leave the untargeted evaluation seats unchanged.
        deck.rationalism_waits = deck.wants("rationalism")
            && g.rules.policies.get("rationalism").is_some_and(|policy| {
                policy
                    .civic
                    .is_none_or(|civic| g.players[now.pid].civics.contains(&civic))
            })
            && self
                .active_victory_target(g)
                .is_some_and(|target| target != VictoryTarget::Domination)
            && !now
                .cities
                .iter()
                .any(|cid| g.city_qualifies_for_rationalism(&g.cities[cid]));
        if deck.rationalism_waits {
            deck.set_aside("rationalism");
            think!(self.journal(), Policies, Detail, "Rationalism waits";
                   "no active Campus building in a city of 15 Population or with 4 base Campus adjacency");
        }
        // On a Science seat, defer zero-yield Military Research when the
        // empire holds zero qualifying buildings (in BBG, Armories, Shipyards,
        // Hangars, and Medieval Walls also qualify).
        let military_research_buildings: &[&str] = if g.base_ruleset.uses_bbg() {
            &[
                "armory",
                "military_academy",
                "shipyard",
                "seaport",
                "hangar",
                "medieval_walls",
                "renaissance_walls",
            ]
        } else {
            &["military_academy", "seaport", "renaissance_walls"]
        };
        let military_research_waits = now.objective == GrandStrategy::Science
            && deck.wants("military_research")
            && !now.has_working(g, military_research_buildings);
        if military_research_waits {
            deck.set_aside("military_research");
        }
        // `settler-card-needs-a-settler`: drop dead Expropriation/Colonization
        // when no city is training a Settler (e.g. after Urban Planning
        // obsoletes or under an Expansion strategy fallback).
        self.defer_idle_settler_cards(
            g,
            now.pid,
            &now.cities,
            &mut deck.cards,
            &mut deck.without_yield,
        );
        // When deferring zero-yield `military_research` leaves fewer desired
        // cards than newly retired slots plus a dead Settler card, offer one
        // more available productive card so the idle Settler card is still
        // evicted without slotting dead `military_research`.
        if military_research_waits
            && g.players[now.pid].policies.iter().any(|card| {
                matches!(card.as_str(), "expropriation" | "colonization")
                    && deck.without_yield.contains(card.as_str())
            })
        {
            let fallback = [
                "liberalism",
                "civil_prestige",
                "triangular_trade",
                "town_charters",
                "free_market",
                "master_artisans",
                "craftsmen",
                "gunboat_diplomacy",
            ]
            .into_iter()
            .find(|&card| {
                let policy = Name::new(card);
                !deck.wants(card)
                    && !g.players[now.pid].policies.contains(&policy)
                    && g.policy_available(now.pid, policy)
            });
            deck.cards.extend(fallback);
        }
    }

    /// Ranks Craftsmen (or BBG's Master Artisans) ahead of routine Logistics
    /// while the empire is at peace.
    fn keep_the_craftsmen(&self, g: &Game, now: &Outlook, deck: &mut Deck) {
        if !deck.wants("logistics") {
            return;
        }
        let Some(production) =
            self.domination_craftsmen_production(g, now.pid, &now.cities, now.at_major_war)
        else {
            return;
        };
        let card = self.domination_iz_adjacency_card(g, now.pid);
        deck.craftsmen_stay = true;
        deck.leave_out(card);
        if let Some(at) = deck.cards.iter().position(|c| *c == "logistics") {
            deck.cards.insert(at, card);
        }
        think!(self.journal(), Policies, Detail, "{} keeps the industrial output", plain(card);
               "standing Industrial Zones gain {production:.1} Production per turn; \
                routine Logistics ranks below it while at peace");
    }

    /// The upgrade discount leads a Domination seat's list. On the other lanes it comes
    /// last (`seats.rs`).
    fn cheapen_the_upgrades(&self, g: &Game, now: &Outlook, deck: &mut Deck) {
        deck.upgrade = self.all_lane_upgrade_policy(g, now.pid);
        if let Some(card) = deck.upgrade.filter(|_| now.for_domination) {
            deck.lead_with(card);
        }
    }

    // `medina-quarter-houses-the-districts`: while housing-limited cities
    // with three specialty districts qualify, the housing card joins the
    // portfolio here, ahead of the plan's ordinary cards but behind every
    // card inserted at the front below (a wartime gold card, a treasury
    // card); see `advanced/medina_quarter.rs`. `None` with the gene off.
    fn house_the_districts(&self, g: &Game, now: &Outlook, deck: &mut Deck) {
        deck.medina = self.medina_quarter_wanted(g, now.pid);
        if deck.medina.is_some() {
            deck.lead_with("medina_quarter");
        }
    }

    fn earn_the_gold(&self, g: &Game, now: &Outlook, deck: &mut Deck) {
        let player = &g.players[now.pid];
        deck.wartime_income = self.domination_wartime_gold_card_pays(
            g,
            now.pid,
            now.at_major_war,
            now.staged_conquest,
            now.recovery_reserve,
        );
        if let Some(marginal) = deck.wartime_income {
            deck.lead_with("economic_union");
            think!(self.journal(), Policies, Detail,
                   "Economic Union funds the wartime army";
                   "{:.0} Gold at {:+.1}/turn; the card adds about {marginal:.1} Gold/turn \
                    and a policy swap must not bankrupt the campaign",
                   player.gold, player.gold_per_turn);
        }
        // `merchant-confederation-earns-its-slot`: see
        // `merchant_confederation_pays`. Ahead of the first diplomatic card
        // the plan names other than a loyalty Praetorium, so Gunboat
        // Diplomacy and Cryptography no longer evict it, and a desired card
        // itself, so the ordinary rule keeps it slotted.
        if let Some((envoys, gold)) = self.merchant_confederation_pays(g, now.pid) {
            // `merchant-confederation-earns-its-slot-2`: the paying card may take
            // a diplomatic seat from a wanted card ranked after it.
            deck.merchant_takes_a_seat = self.merchant_confederation_earns_its_slot_2;
            deck.leave_out("merchant_confederation");
            let skip_isa = self.plays_planning_rules()
                && now.objective == GrandStrategy::Science
                && (player
                    .policies
                    .contains(&crate::name!("international_space_agency"))
                    || g.policy_available(now.pid, crate::name!("international_space_agency")))
                && g.players
                    .iter()
                    .filter(|other| {
                        other.alive
                            && other.is_city_state()
                            && g.suzerain_of(other.id) == Some(now.pid)
                    })
                    .count()
                    >= 2;
            let at = deck
                .cards
                .iter()
                .position(|card| {
                    *card != "praetorium"
                        && !(skip_isa && *card == "international_space_agency")
                        && g.rules
                            .policies
                            .get(card)
                            .is_some_and(|spec| spec.slot == "diplomatic")
                })
                .unwrap_or(deck.cards.len());
            deck.cards.insert(at, "merchant_confederation");
            think!(self.journal(), Policies, Detail,
                   "Merchant Confederation pays the envoys";
                   "merchant-confederation-earns-its-slot: {envoys} Envoys placed, about {gold:.0} Gold a turn; \
                    wanted at {} of {} in the {} portfolio",
                   at + 1, deck.cards.len(), now.objective.as_str());
        }
        // `urban-planning-fills-the-slot`: Urban Planning at the tail of the
        // portfolio, so it fills a free slot and evicts only an orphaned timed
        // economy card: a Builder or Settler card whose window has closed
        // (Serfdom after its Builder finished, Colonization with no Settler),
        // which the plan no longer wants. A held Urban Planning stays wanted.
        deck.urban_planning_fills =
            self.urban_planning_fills_the_slot && !deck.wants("urban_planning") && {
                let card = crate::name!("urban_planning");
                player.policies.contains(&card) || g.policy_available(now.pid, card)
            };
        if deck.urban_planning_fills {
            deck.cards.push("urban_planning");
        }
        // `bankruptcy-exits-the-drain`: the gold cards that pay go first while
        // the treasury holds less than one turn of the deficit. See
        // `advanced/solvency.rs`.
        let drain_cards = self.drain_gold_cards(g, now.pid);
        if !drain_cards.is_empty() {
            for &(card, _) in drain_cards.iter().rev() {
                deck.lead_with(card);
            }
            think!(self.journal(), Policies, Detail,
                   "Gold cards first to leave the bankruptcy drain";
                   "bankruptcy-exits-the-drain: {:.0} Gold at {:+.1} a turn; {}",
                   player.gold, player.gold_per_turn,
                   drain_cards.iter().map(|(card, gold)| format!("{} about {gold:.0}", plain(card)))
                       .collect::<Vec<_>>().join(", "));
            deck.out_of_the_drain = drain_cards.into_iter().map(|(card, _)| card).collect();
        }
    }

    fn hasten_the_walls(&self, g: &Game, now: &Outlook, deck: &mut Deck) {
        if let Some((capital, turns)) = self.native_duel_limes_window(g, now.pid) {
            deck.limes = Some(Limes::ForTheCapital);
            deck.lead_with("limes");
            think!(self.journal(), Policies, Detail, "Limes hastens the walls of {}", g.cities[&capital].name;
                   "a free native policy window while the capital has a paid wall with a {turns:.0}-turn host quote and a dry rival approach");
        } else if let Some(wall_cities) = self.wartime_limes_window(g, now.pid, now.at_major_war) {
            deck.limes = Some(Limes::InWartime);
            deck.lead_with("limes");
            think!(self.journal(), Policies, Detail, "Limes hastens wartime walls";
                   "{wall_cities} {} building or starting defensive buildings under war or threat (+100% wall Production)",
                   if wall_cities == 1 { "city is" } else { "cities are" });
        }
    }

    // `policy-swap-keeps-the-army-paid`: income is projected against the
    // deck the turn began with. While the deck the base review (or a
    // government change) left projects zero or less, the paying cards it
    // gave up are wanted back first. `None` with the gene off. See
    // `advanced/policy_swap_keeps_the_army_paid.rs`.
    fn keep_the_army_paid(&self, g: &Game, now: &Outlook, deck: &mut Deck) {
        let Some(pay) = self.army_pay(g, now.pid, &deck.cards, deck.wartime_income) else {
            return;
        };
        let back = pay.restores(&g.players[now.pid].policies, |card| {
            g.policy_available(now.pid, *card)
        });
        for (card, projected) in back.into_iter().rev() {
            deck.lead_with(card.as_str());
            deck.kept_for_the_army
                .insert(card, pay.detail(card.as_str(), projected, None));
        }
        deck.army_pay = Some(pay);
    }

    /// If circumstances changed, removes a downside-bearing Dark Age card
    /// immediately. Isolationism must not coexist with a live Settler.
    fn drop_cards_that_no_longer_suit(&self, g: &mut Game, now: &Outlook, deck: &Deck) {
        let unsafe_dark_cards: Vec<Name> = PolicyRulesTable::with_rules(&g.rules, |tbl| {
            g.players[now.pid]
                .policies
                .iter()
                .filter(|&&card| {
                    (tbl.is_dark_age(card, &g.rules)
                        || (self.victory_planning && card.as_str() == "music_censorship"))
                        && !deck.protected.contains(card.as_str())
                })
                .copied()
                .collect()
        });
        for card in unsafe_dark_cards {
            think!(self.journal(), Policies, Decision, "Dropping the situational card {}", plain(&card);
                   "its downside no longer suits the {} plan", now.objective.as_str());
            let _ = g.apply(now.pid, &Action::UnslotPolicy { policy: card });
        }
    }
}

impl Outlook {
    fn has_a_campus(&self, g: &Game) -> bool {
        self.cities
            .iter()
            .any(|city| g.city_has_district_family(&g.cities[city], crate::name!("campus")))
    }

    /// Whether any city has one of `buildings`, unpillaged.
    fn has_working(&self, g: &Game, buildings: &[&str]) -> bool {
        self.cities.iter().any(|city| {
            let city = &g.cities[city];
            city.buildings.iter().any(|building| {
                buildings.contains(&building.as_str())
                    && !city.pillaged_buildings.contains(building)
            })
        })
    }

    /// Whether Robber Barons would earn something and every city can bear its Amenity
    /// price: with none to spare once the card is in, two before it goes in.
    fn robber_barons_pay(&self, g: &Game) -> bool {
        let held = g.players[self.pid]
            .policies
            .contains(&crate::name!("robber_barons"));
        self.has_working(g, &["stock_exchange", "factory"]) && {
            let _memo = g.query_memo();
            self.cities
                .iter()
                .all(|city| g.city_amenity_surplus(&g.cities[city]) >= if held { 0 } else { 2 })
        }
    }
}

#[cfg(test)]
mod yield_protection_tests {
    use super::*;

    fn two_city_iz_board() -> Game {
        let mut g = Game::new_full(2, 32, 20, 22_023, 250, 0, false);
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.improvement = None;
        }
        let c0 = g.found_city_for(0, crate::hex::offset_to_axial(6, 6), None);
        g.found_city_for(1, crate::hex::offset_to_axial(25, 10), None);
        let iz_site = crate::hex::offset_to_axial(7, 6);
        g.cities
            .get_mut(&c0)
            .unwrap()
            .districts
            .insert(crate::name!("industrial_zone"), iz_site);
        g.map.tiles.get_mut(&iz_site).unwrap().district = Some(crate::name!("industrial_zone"));
        // Place an Aqueduct (+2) and 4 hills with Quarries/Mines adjacent to the
        // Industrial Zone for >= +5 raw Production adjacency.
        let cap_pos = crate::hex::offset_to_axial(6, 6);
        let adj_tiles: Vec<_> = crate::hex::neighbors(iz_site)
            .into_iter()
            .filter(|&n| n != cap_pos)
            .take(5)
            .collect();
        if let Some(&aq_site) = adj_tiles.first() {
            g.cities
                .get_mut(&c0)
                .unwrap()
                .districts
                .insert(crate::name!("aqueduct"), aq_site);
            if let Some(tile) = g.map.tiles.get_mut(&aq_site) {
                tile.district = Some(crate::name!("aqueduct"));
            }
        }
        for &n in adj_tiles.iter().skip(1) {
            if let Some(tile) = g.map.tiles.get_mut(&n) {
                tile.hills = true;
                tile.resource = Some(crate::name!("stone"));
                tile.improvement = Some(crate::name!("quarry"));
            }
        }
        g.board_written();
        g
    }

    #[test]
    fn earned_gov_communism_and_five_year_plan_rank_ahead_of_tail_filler() {
        let mut g = two_city_iz_board();
        for civic in [
            "guilds",
            "ideology",
            "cold_war",
            "diplomatic_service",
            "mobilization",
        ] {
            g.players[0].civics.insert(Name::new(civic));
        }
        g.players[0].government = Some("democracy".into());
        g.players[0].tier_three_government = Some(Name::new("communism"));
        g.players[0].tier_three_legacy_unlocked = true;
        let cap = g.player_city_ids(0)[0];
        g.turn = 10;
        g.players[0].governor_roster.insert(
            "pingala".to_string(),
            crate::game::GovernorState {
                city: Some(cap),
                assigned_turn: 0,
                disabled_until: 0,
                promotions: BTreeSet::new(),
            },
        );
        g.players[0].governors = vec![cap];
        let modern = AdvancedAi::targeting(VictoryTarget::Culture);
        let now = modern.policy_outlook(&g, 0, GrandStrategy::Culture);
        let deck = modern.wanted_cards(&g, &now);
        let comm_pos = deck.cards.iter().position(|c| *c == "gov_communism");
        let fyp_pos = deck.cards.iter().position(|c| *c == "five_year_plan");
        let gunboat_pos = deck.cards.iter().position(|c| *c == "gunboat_diplomacy");
        assert!(
            comm_pos.is_some() && fyp_pos.is_some() && gunboat_pos.is_some(),
            "missing card in deck: comm={comm_pos:?} fyp={fyp_pos:?} gunboat={gunboat_pos:?} deck={:?}",
            deck.cards
        );
        assert!(comm_pos.unwrap() < gunboat_pos.unwrap());
        assert!(fyp_pos.unwrap() < gunboat_pos.unwrap());

        let legacy = AdvancedAi::legacy();
        let leg_now = legacy.policy_outlook(&g, 0, GrandStrategy::Culture);
        let leg_deck = legacy.wanted_cards(&g, &leg_now);
        assert!(!leg_deck.wants("gov_communism"));
    }

    #[test]
    fn craftsmen_ranks_behind_levee_at_peace_and_stands_down_during_major_war() {
        let mut g = two_city_iz_board();
        for civic in ["guilds", "mobilization", "cold_war"] {
            g.players[0].civics.insert(Name::new(civic));
        }
        let modern = AdvancedAi::targeting(VictoryTarget::Science);
        let peace_now = modern.policy_outlook(&g, 0, GrandStrategy::Science);
        let peace_deck = modern.wanted_cards(&g, &peace_now);
        let levee_pos = peace_deck.cards.iter().position(|c| *c == "levee_en_masse");
        let craft_pos = peace_deck.cards.iter().position(|c| *c == "craftsmen");
        let crypto_pos = peace_deck.cards.iter().position(|c| *c == "cryptography");
        assert!(levee_pos.is_some() && craft_pos.is_some() && crypto_pos.is_some());
        assert!(
            levee_pos.unwrap() < craft_pos.unwrap() && craft_pos.unwrap() < crypto_pos.unwrap(),
            "peaceful Craftsmen must sit behind Levee en Masse and ahead of Cryptography"
        );

        g.at_war.insert((0, 1));
        let war_now = modern.policy_outlook(&g, 0, GrandStrategy::Science);
        let war_deck = modern.wanted_cards(&g, &war_now);
        assert!(
            !war_deck.wants("craftsmen"),
            "Craftsmen must stand down during a major war"
        );
    }

    #[test]
    fn bbg_science_deck_includes_empirical_method_master_artisans_and_kolkhoz() {
        let mut options = crate::game::GameOptions::new(2, 24, 16, 40_121, 250, 0);
        options.base_ruleset = crate::setup::BaseRuleset::Bbg;
        options.barbarians = false;
        let mut g = Game::new_with(options);
        if g.player_city_ids(0).is_empty() {
            let settler = g
                .player_unit_ids(0)
                .into_iter()
                .find(|unit| g.units[unit].kind == "settler")
                .unwrap();
            g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
        }
        for cid in g.player_city_ids(0) {
            let pos = g.cities[&cid].pos;
            let nbrs = g.nbrs(pos);
            let city = g.cities.get_mut(&cid).unwrap();
            city.districts.insert(Name::new("campus"), nbrs[0]);
            city.districts.insert(Name::new("industrial_zone"), nbrs[1]);
        }
        for civic in ["civil_engineering", "class_struggle", "mobilization"] {
            g.players[0].civics.insert(Name::new(civic));
        }
        g.players[0].government = Some("communism".into());
        let ai = AdvancedAi::targeting(VictoryTarget::Science);
        let now = ai.policy_outlook(&g, 0, GrandStrategy::Science);
        let deck = ai.wanted_cards(&g, &now);
        assert!(
            deck.wants("empirical_method"),
            "BBG Science deck must include empirical_method after civil_engineering: {:?}",
            deck.cards
        );
        assert!(
            deck.wants("master_artisans"),
            "BBG Science deck must include master_artisans after civil_engineering: {:?}",
            deck.cards
        );
        assert!(
            deck.wants("kolkhoz"),
            "BBG Communism Science deck must include kolkhoz: {:?}",
            deck.cards
        );
        assert!(
            g.policy_available(0, Name::new("empirical_method")),
            "empirical_method must be available in BBG"
        );
    }

    #[test]
    fn bbg_slots_resource_management_gov_autocracy_and_military_command_center() {
        let mut options = crate::game::GameOptions::new(2, 24, 16, 40_129, 250, 0);
        options.base_ruleset = crate::setup::BaseRuleset::Bbg;
        options.barbarians = false;
        let mut g = Game::new_with(options);
        for u in g.player_unit_ids(0) {
            g.remove_unit(u);
        }
        let c1 = g.found_city_for(0, (6, 6), None);
        let c2 = g.found_city_for(0, (12, 6), None);
        let c3 = g.found_city_for(0, (18, 6), None);
        for cid in [c1, c2, c3] {
            let pos = g.cities[&cid].pos;
            let nbrs = g.nbrs(pos);
            let city = g.cities.get_mut(&cid).unwrap();
            city.districts.insert(crate::name!("campus"), nbrs[0]);
            city.buildings.push(crate::name!("monument"));
        }
        // Improve two strategic deposits so Resource Management pays directly.
        let s1 = g.nbrs(g.cities[&c1].pos)[1];
        let s2 = g.nbrs(g.cities[&c2].pos)[1];
        for pos in [s1, s2] {
            let tile = g.map.tiles.get_mut(&pos).unwrap();
            tile.resource = Some(crate::name!("iron"));
            tile.improvement = Some(crate::name!("mine"));
        }
        let aero_pos = g.nbrs(g.cities[&c1].pos)[2];
        g.cities.get_mut(&c1).unwrap().queue.push(Item::District {
            district: crate::name!("aerodrome"),
            pos: aero_pos,
        });
        for civic in ["conservation", "mobilization", "class_struggle"] {
            g.players[0].civics.insert(Name::new(civic));
        }
        g.players[0].government = Some("communism".into());
        g.players[0].tier_one_government = Some(Name::new("autocracy"));
        g.players[0].tier_one_legacy_unlocked = true;
        g.board_written();

        let ai = AdvancedAi::targeting(VictoryTarget::Science);
        let now = ai.policy_outlook(&g, 0, GrandStrategy::Science);
        let deck = ai.wanted_cards(&g, &now);
        assert!(
            deck.wants("resource_management"),
            "BBG Science deck should include resource_management with 2+ improved strategics: {:?}",
            deck.cards
        );
        assert!(
            deck.wants("gov_autocracy"),
            "BBG deck should include earned gov_autocracy with 3+ Monuments in specialty cities: {:?}",
            deck.cards
        );
        assert!(
            deck.wants("military_command_center"),
            "BBG deck should include military_command_center while queueing an Aerodrome: {:?}",
            deck.cards
        );

        let mut frozen = ai.clone();
        frozen.set_rival_rules_frozen();
        let frozen_deck = frozen.wanted_cards(&g, &now);
        assert!(
            !frozen_deck.wants("resource_management"),
            "frozen rival preserves legacy policy deck"
        );
    }

    #[test]
    fn culture_aesthetics_keeps_science_multipliers_when_government_has_spare_slots() {
        let mut options = crate::game::GameOptions::new(2, 24, 16, 903_101, 250, 0);
        options.base_ruleset = crate::setup::BaseRuleset::Bbg;
        options.barbarians = false;
        let mut g = Game::new_with(options);
        for i in 0..3 {
            let cid = g.found_city_for(0, (4 + i * 5, 6), None);
            let pos = g.cities[&cid].pos;
            let nbrs = g.nbrs(pos);
            g.cities
                .get_mut(&cid)
                .unwrap()
                .districts
                .insert(crate::name!("theater_square"), nbrs[0]);
            g.cities
                .get_mut(&cid)
                .unwrap()
                .districts
                .insert(crate::name!("campus"), nbrs[1]);
        }
        for civic in [
            "recorded_history",
            "medieval_faires",
            "civil_engineering",
            "ideology",
        ] {
            g.players[0].civics.insert(Name::new(civic));
        }
        g.players[0].government = Some("democracy".into());
        g.board_written();

        let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
        ai.enable_culture_keeps_its_aesthetics();
        let now = ai.policy_outlook(&g, 0, GrandStrategy::Culture);
        let deck = ai.wanted_cards(&g, &now);
        assert_eq!(deck.cards.first(), Some(&"aesthetics"));
        assert!(
            deck.wants("empirical_method") || deck.wants("natural_philosophy"),
            "Tier-3 Culture government with spare slots must retain Campus adjacency card beside Aesthetics: {:?}",
            deck.cards
        );
        assert!(
            deck.wants("five_year_plan"),
            "planning Culture deck before Computers should include five_year_plan when offered: {:?}",
            deck.cards
        );
    }
}
