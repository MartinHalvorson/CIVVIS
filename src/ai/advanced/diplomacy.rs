//! The diplomatic turn: how `AdvancedAi` deals with other civilizations.
//!
//! `advanced_diplomacy` runs it: deals in and out (`incoming_deal_value`,
//! `strategic_bilateral_trade`), alliances (`propose_strategic_alliance`),
//! and when to open a war (`preferred_war_opening`, `strike_when_staged` and
//! the staging checks behind them).
//! `congress_choice` votes in the World Congress, `advanced_envoys` places
//! envoys with city-states, and `advanced_spies` runs the spy corps.
//!
//! Moved verbatim out of the one `impl AdvancedAi` block in `advanced.rs`
//! (2026-11-04). Methods the rest of the controller calls are `pub(super)`;
//! the code is otherwise unchanged.

use super::*;
use crate::game::EmergencyProposal;

mod closing_ballot;
mod home_front_truce;
mod host_world_leader;
mod match_point;
mod team_front;
#[cfg(test)]
mod tournament_ballots;

impl AdvancedAi {
    /// Called by the tournament for every major. Outside the tournament
    /// a single-objective evaluation can still isolate its chosen finish.
    pub fn enable_tournament_ballots(&mut self) {
        self.tournament_ballots = true;
    }

    /// A refusal can exhaust the turn's planning frames before Diplomacy
    /// runs. Check only our own missing regular ballots on the board, then
    /// choose on a fresh view that hides other players' votes.
    pub(in crate::ai) fn finish_tournament_ballots(&self, board: &mut Game, pid: usize) {
        let missing = |r: &CongressResolution| {
            !r.ballots.contains_key(&pid)
                && !r.choices.is_empty()
                && !r.id.starts_with("emergency:")
        };
        if !self.tournament_ballots
            || !board
                .congress
                .as_ref()
                .is_some_and(|s| board.turn < s.closes && s.resolutions.iter().any(missing))
            || !board.host_observed.is_empty()
            || board.is_arena()
            || !board.players[pid].alive
            || !board.players[pid].is_major()
            || board
                .cities
                .values()
                .any(|c| c.owner == pid && c.captured_from.is_some())
        {
            return;
        }
        self.cast_host_world_leader_ballot(board, pid);
        let view = board.player_decision_view(pid);
        let Some(session) = &view.congress else {
            return;
        };
        // The usual journal stamp lives in ordinary planning, which this
        // seat may never have reached.
        self.journal().begin_turn(board.turn, pid);
        let strategy = self
            .current_plan()
            .map_or(GrandStrategy::Expansion, |p| p.strategy);
        for resolution in session.resolutions.iter().filter(|r| missing(r)) {
            if let Some(choice) = self.congress_choice(&view, pid, resolution, strategy) {
                let action = Action::CongressVote {
                    resolution: Name::new(&resolution.id),
                    choice: choice.clone(),
                    votes: 1,
                };
                if board.apply(pid, &action).is_ok() {
                    think!(self.journal(), Diplomacy, Decision,
                           "Voting {} on {}", plain(&choice), plain(&resolution.id);
                           "casting the free vote before ending the turn");
                }
            }
        }
    }

    /// `denial-nearest-finish`: a rival whose victory is urgent, that our
    /// military outweighs [`DENIAL_FAR_REACH_RATIO`] times over, is worth a
    /// march past the ordinary 18-tile declaration range, out to
    /// [`DENIAL_FAR_REACH_TILES`]. A G24 replay (civvis-20261003T060034Z)
    /// retargeted Sweden's culture race at turn 194 at 1,567 power against 81
    /// and stopped on "no city of theirs is within 18 tiles of one of mine";
    /// Sweden won at turn 205.
    pub(super) fn denial_reaches_far(
        &self,
        g: &Game,
        pid: usize,
        target: usize,
        objective: Pos,
    ) -> bool {
        self.denial_nearest_finish
            && self.active_victory_target(g) == Some(VictoryTarget::Domination)
            && self.urgent_victory_threat(g, target)
            && g.military_power(pid) >= DENIAL_FAR_REACH_RATIO * g.military_power(target).max(1.0)
            && g.player_city_ids(pid)
                .iter()
                .any(|city| g.wdist(g.cities[city].pos, objective) <= DENIAL_FAR_REACH_TILES)
    }

    /// How many votes to put behind this turn's Congress choice.
    ///
    /// The shipped rule reads the posture of the turn the session sits on.
    /// See `lane_votes_its_favor` for why an assigned diplomatic lane is
    /// usually in some other posture when that happens.
    pub(super) fn congress_ballot_size(
        &self,
        g: &Game,
        pid: usize,
        strategy: GrandStrategy,
    ) -> u32 {
        let lane_votes =
            self.lane_votes_its_favor && self.victory_target == Some(VictoryTarget::Diplomacy);
        if strategy == GrandStrategy::Diplomacy || lane_votes {
            g.congress_affordable_votes(pid)
        } else {
            1
        }
    }

    /// Calibrated Gold tribute reservation price for an incoming peace offer
    /// from a `denied_partner` in a non-Domination, non-denial, non-breach
    /// war.
    ///
    /// Live Deity ledger (`origin/ledger`, 2026-12-20..24, 35 logs, 28
    /// verified accepted peaces): 27 of 28 were accepted by rivals stronger
    /// than our seat (median 5.1x military), with accepted lump-Gold-only
    /// deals at 10-15 Gold and peace-counter Gold equivalents (`gold + 30*gpt`)
    /// of median 31 Gold by turn 60 (max 60) and median 60 Gold after turn 60
    /// (p75 60, max 90), paid from treasuries of median 54-60 Gold (most
    /// accepted offers paying `1-2` GPT over 30 turns). `incoming_deal_value`
    /// prices `give_gold + give_gpt * deal_turns` against this era-scaled
    /// reservation (15 Gold in Ancient, +10/era, capped at 60 Gold).
    /// Shipped Civ VI gates war duration on
    /// `GlobalParameters.DIPLOMACY_WAR_MIN_TURNS` (10) and
    /// `DIPLOMACY_PEACE_MIN_TURNS` (10)
    /// (`Base/Assets/Gameplay/Data/GlobalParameters.xml:248,260`), runs
    /// multi-turn Gold deals for 30 turns
    /// (`Base/Assets/UI/DiplomacyDealView.lua:84,940-944`), and clears
    /// war weariness on `WAR_WEARINESS_DECAY_PEACE_DECLARED` (2000, `:617`),
    /// rather than requiring 260+ Gold from an early-game target.
    pub(super) fn denied_peace_tribute_price(g: &Game) -> f64 {
        (15.0 + 10.0 * (g.world_era as f64)).min(60.0)
    }

    pub(super) fn incoming_deal_value(
        &self,
        g: &Game,
        pid: usize,
        deal: &DiplomaticDeal,
        plan: &StrategicPlan,
    ) -> f64 {
        let partner = deal.from;
        let my_power = g.military_power(pid);
        let partner_power = g.military_power(partner);
        let grievance = g.players[pid]
            .grievances
            .get(&partner)
            .copied()
            .unwrap_or(0.0);
        let fatigued = self.major_war_since.is_some_and(|started| {
            g.turn.saturating_sub(started) >= 24
                && g.turn.saturating_sub(self.last_campaign_progress) >= 12
        });
        let fatigued = fatigued
            && !self.domination_front_crushed(g, pid, partner)
            && !self.domination_siege_is_progressing(g, pid, partner, plan)
            && !self.domination_siege_train_mobilizing(g, pid, partner, plan);
        let denied_partner = plan.target_player == Some(partner)
            && (plan.strategy == GrandStrategy::Conquest
                || g.is_at_war(pid, partner)
                || self.rival_victory_pressure(g, partner).progress >= 78);

        let deal_turns = g.diplomatic_deal_turns() as f64;
        let offered_gold = deal.give_gold + deal.give_gpt * deal_turns;
        let requested_gold = deal.request_gold + deal.request_gpt * deal_turns;
        let mut value = offered_gold - requested_gold;
        if deal.peace {
            let active_conquest_hold = !self.battlefront_observation
                || offered_gold <= requested_gold
                || self.active_victory_target(g) == Some(VictoryTarget::Domination)
                || self.rival_victory_pressure(g, partner).progress >= 78
                || self.domination_front_crushed(g, pid, partner)
                || self.domination_siege_is_progressing(g, pid, partner, plan)
                || self.domination_siege_train_mobilizing(g, pid, partner, plan)
                || self.sieges.iter().any(|(cid, siege)| {
                    siege.stage == super::siege_train::SiegeStage::Take
                        && g.cities.get(cid).is_some_and(|city| city.owner == partner)
                });
            value += if my_power < partner_power * 0.85 || fatigued {
                320.0
            } else if denied_partner {
                // Recovery is a temporary battlefield posture, not an order
                // to abandon the campaign. A locally threatened city can put
                // an overwhelmingly stronger attacker into Recovery for one
                // assessment window; keep refusing its active target's white
                // peace until the army is actually outmatched or fatigued.
                // Realistic Gold tribute in a non-Domination, non-denial,
                // non-breach war uses the era-scaled price calibrated against
                // live Deity accepted peaces rather than the 260 Gold wall.
                if active_conquest_hold {
                    -260.0
                } else {
                    -Self::denied_peace_tribute_price(g)
                }
            } else if plan.strategy == GrandStrategy::Recovery {
                320.0
            } else {
                35.0
            };
        } else if denied_partner {
            return -1_000.0;
        }
        if deal.open_borders {
            let seeking_culture = plan.strategy == GrandStrategy::Culture
                || self.active_victory_target(g) == Some(VictoryTarget::Culture);
            if !seeking_culture && self.is_culture_open_borders_threat(g, pid, partner) {
                return -1_000.0;
            }
            value += match plan.strategy {
                GrandStrategy::Culture => 70.0,
                GrandStrategy::Conquest => 45.0,
                _ => 25.0,
            };
        }
        // `faith-war-at-match-point-2`: never lock out a defensive faith war
        // behind a friendship or alliance with an imminent religious victor.
        // Likewise, never accept a friendship or alliance with a rival an
        // active `city_campaign` plan already targets, nor with a stronger
        // rival tourists have begun to visit, nor with anybody where only
        // conquest wins.
        if (deal.friendship || deal.alliance.is_some())
            && (self.faith_war_v2_bars_pact(g, pid, partner)
                || self.culture_leader_bars_pact(g, pid, partner)
                || self.campaign_bars_pact(g, pid, partner)
                || self.only_opposing_team(g, pid, partner)
                || self.conquest_bars_pacts(g, pid))
        {
            return -1_000.0;
        }
        if deal.friendship {
            value += if plan.strategy == GrandStrategy::Diplomacy {
                80.0
            } else {
                40.0
            };
        }
        if let Some(alliance) = deal.alliance.as_deref() {
            value += match (plan.strategy, alliance) {
                (GrandStrategy::Science, "research")
                | (GrandStrategy::Culture, "cultural")
                | (GrandStrategy::Religion, "religious")
                | (GrandStrategy::Conquest | GrandStrategy::Recovery, "military")
                | (GrandStrategy::Expansion | GrandStrategy::Diplomacy, "economic") => 150.0,
                (GrandStrategy::Diplomacy, _) => 110.0,
                _ => 55.0,
            };
        }
        if let Some(target) = deal.joint_war_target {
            let strategic_target = plan.target_player == Some(target)
                || self.rival_victory_pressure(g, target).progress >= 78;
            value += if strategic_target {
                300.0
            } else {
                // A Joint War is a 30-turn commitment, not a free diplomatic
                // favour. Do not accept a human/AI proposal that pulls this
                // plan off its own objective.
                -300.0
            };
        }
        if let Some(promise) = deal.promise.as_deref() {
            let conflicts_with_plan = matches!(
                (plan.strategy, promise),
                (GrandStrategy::Expansion, "no_settling")
                    | (GrandStrategy::Religion, "no_conversion")
                    | (GrandStrategy::Culture, "no_excavating")
            );
            value += if conflicts_with_plan { -130.0 } else { 20.0 };
        }
        value - grievance * 0.8
    }

    /// Whether this seat would accept a Declaration of Friendship from `from`, by the same
    /// judgement that answers one in our own game (`incoming_deal_value`). In a person's
    /// Single Player game two engines cannot send each other one, so each says beforehand
    /// whose it would take (`hotseat_deals::pact_welcome`).
    pub fn welcomes_a_pact(&self, g: &Game, pid: usize, from: usize) -> bool {
        let Some(plan) = self.plan.as_ref() else {
            return false;
        };
        let offer = DiplomaticDeal {
            id: 0,
            from,
            to: pid,
            give_gold: 0.0,
            give_gpt: 0.0,
            request_gold: 0.0,
            request_gpt: 0.0,
            open_borders: false,
            friendship: true,
            peace: false,
            alliance: None,
            joint_war_target: None,
            promise: None,
            demand: false,
            expires: g.turn,
        };
        !g.is_at_war(pid, from)
            && self.incoming_deal_value(g, pid, &offer, plan) >= 0.0
            && !self.edge_rush_refuses_deal(g, from, true, false)
    }

    /// Maximum mutually profitable surplus exchanges closed in one market cycle.
    const MAX_SURPLUS_DEALS_PER_CYCLE: usize = 3;

    /// Clears surplus duplicate Luxuries, surplus Strategic stockpiles, non-Diplomatic
    /// Favor, and missing Luxuries (while any own city is below Ecstatic, `< 3`
    /// Amenity surplus) through mutually profitable `quick_deals`.
    ///
    /// The live seat has no such cycle. Its lots of ten went out at the book's
    /// 200 Gold, which 3% of 77 real quotes for Horses reach, and a turn has
    /// room for one deal: 14 replayed games had 117 more of these offers and 43
    /// fewer asks for a luxury. The live seat's own market turns are in
    /// `civvis_orders/luxury_market.rs`, at prices rivals have paid.
    ///
    /// Guarded on `self.victory_planning` so `AdvancedAi::legacy()` stays unchanged.
    fn clear_surplus_market_deals(
        &self,
        g: &mut Game,
        pid: usize,
        excluded_partner: Option<usize>,
        objective: GrandStrategy,
        culture_threats: &BTreeSet<usize>,
        science_threats: &BTreeSet<usize>,
    ) {
        let live = !g.host_observed.is_empty();
        if !self.victory_planning || self.base.minor || self.base.barb || live {
            return;
        }
        let need_luxury = g
            .player_city_ids(pid)
            .into_iter()
            .any(|cid| g.city_amenity_surplus(&g.cities[&cid]) < 3);
        let protect_favor = objective == GrandStrategy::Diplomacy
            || self.active_victory_target(g) == Some(VictoryTarget::Diplomacy);
        for _ in 0..Self::MAX_SURPLUS_DEALS_PER_CYCLE {
            let best = g
                .quick_deals(pid)
                .into_iter()
                .filter(|deal| Some(deal.partner) != excluded_partner)
                .filter(|deal| {
                    let sell_surplus = deal.direction == "sell"
                        && match deal.category.as_str() {
                            "luxury" | "strategic" => true,
                            "favor" => !protect_favor,
                            _ => false,
                        };
                    let buy_amenity =
                        need_luxury && deal.direction == "buy" && deal.category == "luxury";
                    sell_surplus || buy_amenity
                })
                .filter(|deal| {
                    self.culture_deal_allowed(deal, culture_threats)
                        && self.science_denial_deal_allowed(deal, science_threats)
                        && self.military_strategic_deal_allowed(g, pid, deal)
                })
                .filter(|deal| deal.my_value >= 2.0 && deal.partner_value >= 2.0)
                .max_by(|left, right| {
                    self.base
                        .deal_objective(left)
                        .total_cmp(&self.base.deal_objective(right))
                        .then_with(|| right.partner.cmp(&left.partner))
                        .then_with(|| right.item.cmp(&left.item))
                });
            let Some(deal) = best else {
                break;
            };
            if !self.base.close_quick_deal(g, pid, deal) {
                break;
            }
        }
    }

    pub(super) fn strategic_bilateral_trade(
        &self,
        g: &mut Game,
        pid: usize,
        excluded_partner: Option<usize>,
        strategy: GrandStrategy,
    ) {
        let objective = self
            .victory_target
            .map(VictoryTarget::strategy)
            .unwrap_or(strategy);
        let trade_turn = g.turn % 6 == pid as u32 % 6;
        let surplus_turn = self.victory_planning
            && !self.base.minor
            && !self.base.barb
            && g.host_observed.is_empty()
            && g.turn % 2 == pid as u32 % 2;
        let can_keep_borders_open = objective == GrandStrategy::Culture
            && (self.culture_keeps_every_border_open || self.culture_keeps_every_border_open_2)
            && !self.lane_lost;
        let can_regular_trade = trade_turn
            && (objective == GrandStrategy::Culture || (!self.base.minor && !self.base.barb));
        let wants_passage_journal =
            trade_turn && self.journal().wants(crate::reasoning::Level::Decision);
        if !can_keep_borders_open
            && !self.foreign_site_buys_the_open_border
            && !can_regular_trade
            && !surplus_turn
            && !wants_passage_journal
        {
            return;
        }
        let culture_threats = self.culture_trade_threats(g, pid);
        let culture_ob_threats = self.culture_open_borders_threats(g, pid);
        // `science-threat-denial`: passage and Great Works are the two
        // sales that pay a rival's space race. Empty when the gene is off.
        // See `advanced/science_threat_denial.rs`.
        let science_threats = self.science_threat_seats(g, pid);
        // `passage-waits-past-the-opening`: the rivals whose Open Borders this
        // seat does not buy this turn, every one in the opening and after it
        // any rival over 1.5x our military. Empty with the gene off. See
        // `advanced/passage_waits_past_the_opening.rs`.
        let passage_holds = if can_regular_trade || wants_passage_journal {
            self.passage_holds(g, pid)
        } else {
            BTreeMap::new()
        };
        if wants_passage_journal && !passage_holds.is_empty() {
            self.journal_withheld_passages(g, pid, excluded_partner, &passage_holds);
        }
        // `culture-keeps-every-border-open`: every rival's passage, every
        // turn, once our tourism is worth multiplying. Exact no-op while the
        // gene is off. See `advanced/culture_open_borders.rs`.
        if can_keep_borders_open
            && self.keep_every_border_open(
                g,
                pid,
                excluded_partner,
                &culture_threats,
                &science_threats,
            ) > 0
        {
            if trade_turn || surplus_turn {
                self.clear_surplus_market_deals(
                    g,
                    pid,
                    excluded_partner,
                    objective,
                    &culture_threats,
                    &science_threats,
                );
            }
            return;
        }
        // `foreign-site-buys-the-open-border`: a held Margaret Mead or
        // Charles Darwin whose every site lies behind a closed border buys
        // one passage there, in any lane. Exact no-op while the gene is off.
        // See `advanced/foreign_site_open_border.rs`.
        if self.foreign_site_buys_the_open_border(
            g,
            pid,
            excluded_partner,
            &culture_threats,
            &science_threats,
        ) {
            return;
        }
        if objective == GrandStrategy::Culture && trade_turn {
            let deals: Vec<_> = g
                .quick_deals(pid)
                .into_iter()
                .filter(|deal| Some(deal.partner) != excluded_partner)
                .filter(|deal| {
                    self.culture_deal_allowed(deal, &culture_threats)
                        && !(deal.direction == "sell"
                            && deal.item == "open_borders"
                            && culture_ob_threats.contains(&deal.partner))
                        && self.science_denial_deal_allowed(deal, &science_threats)
                        && Self::passage_deal_allowed(deal, &passage_holds)
                        && self.military_strategic_deal_allowed(g, pid, deal)
                })
                .filter(|deal| deal.my_value >= 2.0 && deal.partner_value >= 2.0)
                .collect();
            let mut closed = false;
            let best = deals
                .iter()
                .filter(|deal| deal.item == "open_borders" && deal.direction == "buy")
                .max_by(|left, right| {
                    g.domestic_tourists(left.partner)
                        .cmp(&g.domestic_tourists(right.partner))
                        .then_with(|| {
                            self.base
                                .deal_objective(left)
                                .partial_cmp(&self.base.deal_objective(right))
                                .unwrap()
                        })
                        .then_with(|| right.partner.cmp(&left.partner))
                })
                .cloned();
            if let Some(deal) = best {
                closed = self.base.close_quick_deal(g, pid, deal);
            }

            if !closed {
                let best = deals
                    .iter()
                    .filter(|deal| deal.category == "great_work" && deal.direction == "buy")
                    .max_by(|left, right| {
                        self.base
                            .deal_objective(left)
                            .partial_cmp(&self.base.deal_objective(right))
                            .unwrap()
                            .then_with(|| right.partner.cmp(&left.partner))
                            .then_with(|| right.item.cmp(&left.item))
                    })
                    .cloned();
                if let Some(deal) = best {
                    closed = self.base.close_quick_deal(g, pid, deal);
                }
            }

            // A Culture objective preserves its own Great Works. If neither
            // the strategically useful Open Borders direction nor a housed
            // purchase is available, it may still take the best ordinary
            // mutually beneficial quote.
            if !closed {
                let best = deals
                    .into_iter()
                    .filter(|deal| !(deal.category == "great_work" && deal.direction == "sell"))
                    .max_by(|left, right| {
                        self.base
                            .deal_objective(left)
                            .partial_cmp(&self.base.deal_objective(right))
                            .unwrap()
                    });
                if let Some(deal) = best {
                    self.base.close_quick_deal(g, pid, deal);
                }
            }
            self.clear_surplus_market_deals(
                g,
                pid,
                excluded_partner,
                objective,
                &culture_threats,
                &science_threats,
            );
            return;
        }
        if !self.base.minor && !self.base.barb && trade_turn {
            let protect_favor = self.victory_planning
                && (objective == GrandStrategy::Diplomacy
                    || self.active_victory_target(g) == Some(VictoryTarget::Diplomacy));
            let best = g
                .quick_deals(pid)
                .into_iter()
                .filter(|deal| Some(deal.partner) != excluded_partner)
                // Quoted the whole market, a seat in another lane spent its
                // Gold on Great Works, passage and Favor. Those pay a Culture
                // seat, which trades above. See `player_view/deal_quotes.rs`.
                .filter(|deal| {
                    !g.has_deal_quotes(pid)
                        || deal.direction == "sell"
                        || !matches!(deal.category.as_str(), "great_work" | "agreement" | "favor")
                })
                .filter(|deal| {
                    !(protect_favor && deal.direction == "sell" && deal.category == "favor")
                })
                .filter(|deal| {
                    self.culture_deal_allowed(deal, &culture_threats)
                        && !(deal.direction == "sell"
                            && deal.item == "open_borders"
                            && culture_ob_threats.contains(&deal.partner))
                        && self.science_denial_deal_allowed(deal, &science_threats)
                        && Self::passage_deal_allowed(deal, &passage_holds)
                        && self.military_strategic_deal_allowed(g, pid, deal)
                })
                .max_by(|left, right| {
                    self.base
                        .deal_objective(left)
                        .total_cmp(&self.base.deal_objective(right))
                });
            if let Some(deal) =
                best.filter(|deal| deal.my_value >= 2.0 && deal.partner_value >= 2.0)
            {
                self.base.close_quick_deal(g, pid, deal);
            }
            self.clear_surplus_market_deals(
                g,
                pid,
                excluded_partner,
                objective,
                &culture_threats,
                &science_threats,
            );
            return;
        }
        if surplus_turn {
            self.clear_surplus_market_deals(
                g,
                pid,
                excluded_partner,
                objective,
                &culture_threats,
                &science_threats,
            );
        }
    }

    pub(super) fn propose_strategic_alliance(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        denied_partner: Option<usize>,
    ) {
        if self.conquest_bars_pacts(g, pid) {
            return;
        }
        // A level-one alliance generates one Favor on the next turn.  Nobel
        // Peace scores that stream while its host clock is live, so a fixed
        // twelve-turn proposal cadence can throw away up to eleven scoring
        // turns despite a legal ally already being known.  Keep the cadence
        // for ordinary games and even an expiring Peace contest: only bypass
        // it when the next-turn Favor can still reach the host score.
        let nobel_peace_alliance_pays =
            self.nobel_peace_favor_score_value(g, pid, 1.0, 1.0) > f64::EPSILON;
        // `research-alliance-first`: the kind is Research and the cadence is
        // not waited for while a Research Alliance is worth having. Off,
        // `Stock`. See `advanced/research_alliance.rs`.
        let research_first = self.research_alliance_lane(g, pid)
            == research_alliance::ResearchAllianceLane::Research;
        if (!nobel_peace_alliance_pays && !research_first && g.turn % 12 != pid as u32 % 12)
            || !g.players[pid]
                .civics
                .contains(&crate::name!("civil_service"))
        {
            return;
        }
        let kind = if research_first {
            research_alliance::ALLY_RESEARCH_KIND
        } else {
            match plan.strategy {
                GrandStrategy::Science => "research",
                GrandStrategy::Culture => "cultural",
                GrandStrategy::Religion => "religious",
                GrandStrategy::Conquest | GrandStrategy::Recovery => "military",
                GrandStrategy::Expansion | GrandStrategy::Diplomacy => "economic",
            }
        };
        // Empty when `science-threat-denial` is off, so the partner filter
        // below is unchanged.
        let science_threats = self.science_threat_seats(g, pid);
        if g.players[pid]
            .alliances
            .values()
            .any(|alliance| alliance.ends > g.turn && alliance.kind == kind)
        {
            return;
        }
        let pending_with = |partner: usize| {
            g.pending_deals.iter().any(|deal| {
                deal.expires >= g.turn
                    && ((deal.from == pid && deal.to == partner)
                        || (deal.from == partner && deal.to == pid))
            })
        };
        let partner = g
            .players
            .iter()
            .filter(|other| {
                other.id != pid
                    && other.alive
                    && !other.is_minor
                    && !other.is_barbarian
                    && g.has_met(pid, other.id)
                    && Some(other.id) != denied_partner
                    && !g.is_at_war(pid, other.id)
                    && g.can_ally(pid, other.id)
                    && g.alliance_with(pid, other.id).is_none()
                    && !pending_with(other.id)
                    && !g.alliance_kind_taken(pid, other.id, kind)
                    && g.players[pid]
                        .grievances
                        .get(&other.id)
                        .copied()
                        .unwrap_or(0.0)
                        < 75.0
                    && self.rival_victory_pressure(g, other.id).progress < 82
                    // A rival whose clock the Domination army answers is no
                    // ally: the friendship bundled here makes the denial war
                    // illegal for its term. Live King
                    // civvis-20261001T022028Z asked Brazil for a Research
                    // Alliance at turns 125 and 135 while its Catholicism held
                    // two of four majors, and Brazil won at 147. Nor is a
                    // rival still holding the capital Domination needs that
                    // we outgun twice over (`domination_capital_prey`).
                    && !self.domination_counter_target(g, pid, other.id)
                    && !self.domination_capital_prey(g, pid, other.id)
                    // `denial-nearest-finish`: nor a rival whose culture race
                    // is projected to finish within the horizon.
                    && self.nearest_finish_culture_clock(g, other.id).is_none()
                    // `science-threat-denial`: a research agreement hands a
                    // science threat the yield it is winning with, and any
                    // alliance makes the denial war illegal for its whole
                    // term. See `advanced/science_threat_denial.rs`.
                    && !self.science_denial_refuses_alliance(&science_threats, other.id)
                    // `research-alliance-first`: a culture threat, or a
                    // partner inside the cool-down on our last ask. Never off.
                    && !self.research_alliance_barred(g, pid, other.id)
                    // `culture-seat-allies`: nor the science racer, nor the
                    // rival that sets our culture bar. Never off.
                    && !self.culture_seat_ally_barred(g, pid, other.id)
                    // `alliance-remembers-the-refusal`: nor a partner asked
                    // within thirty turns that did not ally. Never off.
                    && !self.alliance_refusal_barred(g, pid, other.id)
                    && !self.only_opposing_team(g, pid, other.id)
                    // `faith-war-at-match-point-2`: nor a founder whose faith
                    // threatens our religious veto. Never off.
                    && !self.faith_war_v2_bars_pact(g, pid, other.id)
                    // Nor a stronger rival tourists have begun to visit. See
                    // `advanced/culture_leader_war.rs`.
                    && !self.culture_leader_bars_pact(g, pid, other.id)
            })
            .max_by(|left, right| {
                let score = |other: usize| {
                    let friendship = if g.are_friends(pid, other) {
                        180.0
                    } else {
                        0.0
                    };
                    // `research-alliance-first`: the partner's science as a
                    // share of ours, the number level 3 pays 10 percent of.
                    // Zero off.
                    let science = self.research_alliance_science_term(g, pid, other, kind);
                    let connected = if g.routes.iter().any(|route| {
                        route.ends > g.turn
                            && ((route.owner == pid
                                && g.cities
                                    .get(&route.dest)
                                    .is_some_and(|destination| destination.owner == other))
                                || (route.owner == other
                                    && g.cities
                                        .get(&route.dest)
                                        .is_some_and(|destination| destination.owner == pid)))
                    }) {
                        70.0
                    } else {
                        0.0
                    };
                    let complement = match kind {
                        "research" => {
                            g.players[other]
                                .techs
                                .difference(&g.players[pid].techs)
                                .count() as f64
                                * 4.0
                        }
                        "cultural" => g.tourism_per_turn(other).min(300.0) * 0.15,
                        "economic" => {
                            g.players
                                .iter()
                                .filter(|minor| minor.alive && minor.is_minor)
                                .filter(|minor| g.suzerain_of(minor.id) == Some(other))
                                .count() as f64
                                * 35.0
                        }
                        "military" => g.military_power(other).min(250.0) * 0.25,
                        "religious" => g.players[other].religion.is_some() as usize as f64 * 45.0,
                        _ => 0.0,
                    };
                    // `culture-seat-allies`: the nearest partner first. Zero off.
                    let near = self.culture_seat_ally_nearness(g, pid, other);
                    friendship + connected + complement + science + near
                        - g.players[pid]
                            .grievances
                            .get(&other)
                            .copied()
                            .unwrap_or(0.0)
                };
                score(left.id)
                    .partial_cmp(&score(right.id))
                    .unwrap()
                    .then_with(|| right.id.cmp(&left.id))
            })
            .map(|other| other.id);
        if let Some(partner) = partner {
            let proposed = g
                .apply(
                    pid,
                    &Action::ProposeDeal {
                        player: partner,
                        give_gold: 0.0,
                        give_gpt: 0.0,
                        request_gold: 0.0,
                        request_gpt: 0.0,
                        // `no_free_passage`: passage is sold, not bundled.
                        open_borders: g.players[pid]
                            .civics
                            .contains(&crate::name!("early_empire")),
                        friendship: true,
                        peace: false,
                        alliance: Some(kind.to_string()),
                    },
                )
                .is_ok();
            if proposed {
                self.research_alliance_note_asked(g, pid, partner, kind);
                self.alliance_note_asked(g, pid, partner);
                if research_first {
                    think!(self.journal(), Diplomacy, Decision,
                           "Proposing a Research Alliance to {}", g.players[partner].civ;
                           "their science is worth allying for, and the handicap does not \
                            touch a shared tech boost or the level-three science share");
                }
            }
        }
    }

    /// The empire a targeted congress penalty is actually pointed at.
    fn congress_counter_target(&self, g: &Game) -> Option<usize> {
        Self::congress_diplomatic_leader(g)
    }

    /// The living major holding the most Diplomatic Victory Points.
    ///
    /// Its own concept, not a fallback: the `world_leader` ballot aims here
    /// whatever the denial layer thinks, because that resolution's ±2 moves
    /// Diplomatic Victory Points and nothing else.
    pub(super) fn congress_diplomatic_leader(g: &Game) -> Option<usize> {
        g.players
            .iter()
            .filter(|player| player.alive && player.is_major())
            .max_by_key(|player| (player.dvp, std::cmp::Reverse(player.id)))
            .map(|player| player.id)
    }

    /// The type of art `pid` holds most of: the Heritage Organization names a
    /// single one of the four.
    fn most_held_art(g: &Game, pid: usize) -> Option<&'static str> {
        ["sculpture", "portrait", "landscape", "religious"]
            .into_iter()
            .map(|object| {
                let held = g.players[pid]
                    .great_work_pieces
                    .iter()
                    .filter(|piece| piece.object.as_deref() == Some(object))
                    .count();
                (held, object)
            })
            .filter(|(held, _)| *held > 0)
            .max_by_key(|(held, object)| (*held, std::cmp::Reverse(*object)))
            .map(|(_, object)| object)
    }

    /// How to vote on a request put to a Special Session.
    fn request_choice(
        &self,
        g: &Game,
        pid: usize,
        proposal: &EmergencyProposal,
        strategy: GrandStrategy,
    ) -> Option<String> {
        let is_aid = crate::game::emergency_is_aid(&proposal.kind);
        if proposal.target == pid {
            return Some(if is_aid { "A:support" } else { "B:oppose" }.to_string());
        }
        if !proposal.eligible.contains(&pid) {
            return None;
        }
        // Those who vote for a request compete for its points. War with
        // the one that asks costs a member its score every turn.
        if is_aid && g.is_at_war(pid, proposal.target) {
            return Some("B:oppose".to_string());
        }
        // A Religious Emergency is no war and can only gain a member
        // something. A Betrayal Emergency also asks the target's friends.
        if !crate::game::emergency_is_a_war(&proposal.kind) {
            return Some("A:support".to_string());
        }
        if g.are_friends(pid, proposal.target) || g.are_allied(pid, proposal.target) {
            return Some("B:oppose".to_string());
        }
        let grievance = g.players[pid]
            .grievances
            .get(&proposal.target)
            .copied()
            .unwrap_or(0.0);
        let threat = self.rival_victory_pressure(g, proposal.target).progress;
        let affordable_war =
            g.military_power(pid) * 1.75 + 20.0 >= g.military_power(proposal.target);
        let support = proposal.kind == "city_state"
            || strategy == GrandStrategy::Diplomacy
            || grievance >= 25.0
            || threat >= 55
            || affordable_war;
        Some(if support { "A:support" } else { "B:oppose" }.to_string())
    }

    /// Call a Special Session on every request this seat would vote for and
    /// can pay.
    pub(super) fn call_special_session(&self, g: &mut Game, pid: usize, strategy: GrandStrategy) {
        while let Some(request) = g
            .requests_open_to(pid)
            .into_iter()
            .find(|request| {
                self.request_choice(g, pid, request, strategy).as_deref() == Some("A:support")
            })
            .map(|request| request.id)
        {
            if g.apply(pid, &Action::CallSpecialSession { request })
                .is_err()
            {
                return;
            }
        }
    }

    pub(super) fn congress_choice(
        &self,
        g: &Game,
        pid: usize,
        resolution: &CongressResolution,
        strategy: GrandStrategy,
    ) -> Option<String> {
        // Those who vote for a competition take part in it.
        if Game::competition_voted_on(&resolution.id).is_some() {
            return Some("A:support".to_string());
        }
        if let Some(proposal) = g.emergency_proposal_for_resolution(&resolution.id) {
            return self.request_choice(g, pid, proposal, strategy);
        }
        // Legacy saves encoded only a target. Preserve their old strategic
        // behavior while new sessions use explicit `A:target`/`B:target`
        // ballots.
        if resolution
            .choices
            .iter()
            .all(|choice| !choice.contains(':'))
        {
            let own = pid.to_string();
            return match resolution.id.as_str() {
                "world_leader" | "international_aid" if strategy == GrandStrategy::Diplomacy => {
                    resolution
                        .choices
                        .iter()
                        .find(|choice| **choice == own)
                        .cloned()
                }
                "world_leader" | "international_aid" => resolution
                    .choices
                    .iter()
                    .filter_map(|choice| {
                        choice.parse::<usize>().ok().map(|target| (choice, target))
                    })
                    .min_by_key(|(_, target)| (g.players[*target].dvp, *target))
                    .map(|(choice, _)| choice.clone()),
                "world_fair" if strategy == GrandStrategy::Culture => resolution
                    .choices
                    .iter()
                    .find(|choice| **choice == own)
                    .cloned(),
                "world_fair" => resolution
                    .choices
                    .iter()
                    .filter_map(|choice| {
                        choice.parse::<usize>().ok().map(|target| (choice, target))
                    })
                    .max_by(|left, right| {
                        g.players[left.1]
                            .culture_lifetime
                            .partial_cmp(&g.players[right.1].culture_lifetime)
                            .unwrap_or(std::cmp::Ordering::Equal)
                            .then_with(|| right.1.cmp(&left.1))
                    })
                    .map(|(choice, _)| choice.clone()),
                _ => resolution.choices.first().cloned(),
            };
        }

        // Who a targeted penalty is pointed at. `world_leader` keeps aiming at
        // the diplomatic leader because its +/-2 moves Diplomatic Victory
        // Points and nothing else; the resolutions that cost an empire real
        // yields aim at whoever is actually about to win. See
        // [`Self::congress_counter_leader`] for what the census measured, and
        // [`Self::congress_counter_target`] for why this is a shared function
        // and not two.
        let diplomatic_leader = Self::congress_diplomatic_leader(g);
        let counter_target = self.congress_counter_target(g);
        let preferred_district = match strategy {
            GrandStrategy::Science => "campus",
            GrandStrategy::Culture => "theater_square",
            GrandStrategy::Religion => "holy_site",
            GrandStrategy::Conquest | GrandStrategy::Recovery => "encampment",
            GrandStrategy::Diplomacy => "diplomatic_quarter",
            GrandStrategy::Expansion => "commercial_hub",
        };
        let preferred_person = match strategy {
            GrandStrategy::Science => "scientist",
            GrandStrategy::Culture => "artist",
            GrandStrategy::Religion => "prophet",
            GrandStrategy::Conquest | GrandStrategy::Recovery => "general",
            GrandStrategy::Diplomacy | GrandStrategy::Expansion => "merchant",
        };
        let preferred_work = match strategy {
            GrandStrategy::Culture => Self::most_held_art(g, pid).unwrap_or("writing"),
            GrandStrategy::Religion => "relic",
            _ => "writing",
        };
        // When Culture victory is open and we are not chasing Culture, vote
        // Outcome B (`0` Tourism, `Expansion2_CongressText.xml:34`) on a
        // threatening rival's most-held Great Work type instead of Outcome A
        // (`+100%` Tourism).
        let heritage_ban_work = if self.victory_planning
            && g.victory_conditions.culture
            && g.world_era >= 4
            && strategy != GrandStrategy::Culture
            && self.active_victory_target(g) != Some(VictoryTarget::Culture)
        {
            let top_culture_rival = self
                .rival_culture_pressures(g)
                .into_iter()
                .filter(|(rival, pressure)| {
                    *rival != pid
                        && !g.same_team(pid, *rival)
                        && g.has_met(pid, *rival)
                        && g.foreign_tourists(*rival)
                            >= super::culture_strategy::CULTURE_THREAT_MIN_TOURISTS
                        && *pressure >= super::culture_strategy::CULTURE_OPEN_BORDERS_PRESSURE
                })
                .max_by_key(|(rival, pressure)| (*pressure, std::cmp::Reverse(*rival)))
                .map(|(rival, _)| rival);
            top_culture_rival.map(|rival| {
                let mut counts: BTreeMap<&'static str, usize> = BTreeMap::new();
                for piece in &g.players[rival].great_work_pieces {
                    let key = match piece.kind.as_str() {
                        "writing" => "writing",
                        "art" | "religious_art" => "art",
                        "artifact" => "artifact",
                        "music" => "music",
                        "relic" => "relic",
                        _ => continue,
                    };
                    *counts.entry(key).or_default() += 1;
                }
                counts
                    .into_iter()
                    .max_by_key(|&(kind, count)| (count, std::cmp::Reverse(kind)))
                    .map_or("writing", |(kind, _)| kind)
            })
        } else {
            None
        };
        let observed = |choice: &str| {
            resolution
                .ballots
                .values()
                .filter(|(cast, _)| cast == choice)
                .map(|(_, votes)| *votes as f64)
                .sum::<f64>()
        };

        resolution.choices.iter().cloned().max_by(|left, right| {
            let score = |choice: &str| {
                let (outcome, target) = Game::congress_choice_parts(choice);
                let target_player = target.parse::<usize>().ok();
                let base = match resolution.id.as_str() {
                    "world_leader" => match (outcome, target_player) {
                        ("A", Some(target))
                            if target == pid && strategy == GrandStrategy::Diplomacy =>
                        {
                            1_000.0
                        }
                        ("B", Some(target))
                            if Some(target) == diplomatic_leader && target != pid =>
                        {
                            900.0
                        }
                        ("A", Some(target)) => 100.0 - 12.0 * g.players[target].dvp as f64,
                        ("B", Some(target)) => 20.0 + 18.0 * g.players[target].dvp as f64,
                        _ => 0.0,
                    },
                    "mercenary_companies" => match (outcome, target) {
                        ("B", "production") => 340.0,
                        ("B", "gold") => 180.0,
                        ("B", "faith") if strategy == GrandStrategy::Religion => 230.0,
                        ("B", "faith") => 90.0,
                        ("A", _) => -120.0,
                        _ => 0.0,
                    },
                    "luxury_policy" => {
                        let own = g.resource_access_count(pid, target) as f64;
                        let rival = g
                            .players
                            .iter()
                            .filter(|player| player.id != pid)
                            .map(|player| g.resource_access_count(player.id, target))
                            .max()
                            .unwrap_or(0) as f64;
                        if outcome == "A" {
                            own * 75.0
                        } else {
                            rival * 55.0 - own * 85.0
                        }
                    }
                    "trade_policy" => match target_player {
                        Some(target) if outcome == "A" && target == pid => 260.0,
                        Some(target)
                            if outcome == "B"
                                && Some(target) == counter_target
                                && target != pid =>
                        {
                            150.0
                        }
                        Some(target)
                            if outcome == "A" && g.alliance_with(pid, target).is_some() =>
                        {
                            120.0
                        }
                        _ => 10.0,
                    },
                    "world_religion" => {
                        if let Some(v2_score) = self.world_religion_v2_choice_score(
                            g, pid, resolution, strategy, outcome, target,
                        ) {
                            v2_score
                        } else {
                            let mine = g.players[pid].religion.as_deref() == Some(target);
                            if outcome == "A" && mine {
                                320.0
                            } else if outcome == "B" && !mine {
                                150.0
                            } else {
                                0.0
                            }
                        }
                    }
                    "urban_development_treaty" => {
                        if outcome == "A" && target == preferred_district {
                            280.0
                        } else if outcome == "A" {
                            80.0
                        } else {
                            -80.0
                        }
                    }
                    "patronage" => {
                        if outcome == "A" && target == preferred_person {
                            280.0
                        } else if outcome == "A" {
                            70.0
                        } else {
                            -100.0
                        }
                    }
                    "military_advisory" => {
                        let own = g
                            .units
                            .values()
                            .filter(|unit| {
                                unit.owner == pid
                                    && g.rules.units[unit.kind].promotion_class == target
                            })
                            .count() as f64;
                        let rival = g
                            .units
                            .values()
                            .filter(|unit| {
                                unit.owner != pid
                                    && g.rules.units[unit.kind].promotion_class == target
                            })
                            .count() as f64;
                        if outcome == "A" {
                            own * 45.0 - rival * 10.0
                        } else {
                            rival * 35.0 - own * 50.0
                        }
                    }
                    "migration_treaty" => match (outcome, target_player) {
                        ("A", Some(target))
                            if target == pid && strategy == GrandStrategy::Expansion =>
                        {
                            220.0
                        }
                        ("B", Some(target)) if target == pid => 140.0,
                        ("A", Some(target)) if target != pid => 35.0,
                        _ => 0.0,
                    },
                    "public_relations" => match (outcome, target_player) {
                        ("B", Some(target)) if target == pid => 230.0,
                        ("A", Some(target))
                            if Some(target) == counter_target && target != pid =>
                        {
                            150.0
                        }
                        _ => 0.0,
                    },
                    "heritage_organization" => {
                        if let Some(ban_kind) = heritage_ban_work {
                            if outcome == "B" && target == ban_kind {
                                300.0
                            } else if outcome == "B" {
                                120.0
                            } else {
                                -120.0
                            }
                        } else if outcome == "A" && target == preferred_work {
                            300.0
                        } else if outcome == "A" {
                            90.0
                        } else {
                            -120.0
                        }
                    }
                    "arms_control" => match target_player {
                        Some(target) => {
                            let inventory = |player: usize| {
                                [
                                    "project_effect:nuclear_devices",
                                    "project_effect:thermonuclear_devices",
                                ]
                                .into_iter()
                                .map(|key| {
                                    g.players[player]
                                        .counters
                                        .get(key)
                                        .copied()
                                        .unwrap_or(0)
                                        .max(0)
                                })
                                .sum::<i64>() as f64
                            };
                            let mine = inventory(pid);
                            let theirs = inventory(target);
                            let major_inventories: Vec<f64> = g
                                .players
                                .iter()
                                .filter(|player| {
                                    player.alive && player.is_major()
                                })
                                .map(|player| inventory(player.id))
                                .collect();
                            let world_total = major_inventories.iter().sum::<f64>();
                            let equalized_total =
                                theirs * major_inventories.len().max(1) as f64;
                            let disarmament = world_total - equalized_total;
                            match outcome {
                                // Outcome A copies the target's stockpile to every
                                // major. Peaceful strategies therefore nominate the
                                // smallest arsenal, not the nuclear leader.
                                "A" if strategy != GrandStrategy::Conquest => {
                                    180.0 + 55.0 * disarmament
                                        - 75.0 * (-disarmament).max(0.0)
                                }
                                "A" => 20.0 + 35.0 * (theirs - mine)
                                    - 45.0 * (equalized_total - world_total).max(0.0),
                                "B" if target != pid => {
                                    let aggression = if matches!(
                                        strategy,
                                        GrandStrategy::Conquest | GrandStrategy::Recovery
                                    ) {
                                        100.0
                                    } else {
                                        55.0
                                    };
                                    90.0 + aggression * theirs
                                }
                                "B" => -500.0,
                                _ => 0.0,
                            }
                        }
                        None => 0.0,
                    },
                    "world_ideology" => {
                        let mine = g.players[pid].government.as_deref() == Some(target);
                        let rival_users = g
                            .players
                            .iter()
                            .filter(|player| {
                                player.id != pid
                                    && player.alive
                                    && player.is_major()
                                    && player.government.as_deref() == Some(target)
                            })
                            .count() as f64;
                        match outcome {
                            "A" if mine => 320.0,
                            "A" => 30.0,
                            "B" if mine => -260.0,
                            "B" => 90.0 + 70.0 * rival_users,
                            _ => 0.0,
                        }
                    }
                    "border_control_treaty" => match (outcome, target_player) {
                        ("A", Some(target)) if target == pid => 300.0,
                        ("B", Some(target)) if target == pid => -240.0,
                        ("B", Some(target)) => {
                            let territory = g
                                .player_city_ids(target)
                                .into_iter()
                                .map(|city| g.cities[&city].owned_tiles.len())
                                .sum::<usize>() as f64;
                            80.0 + territory
                        }
                        _ => 20.0,
                    },
                    "public_works_program" => {
                        let queued = |owner: usize| {
                            g.cities
                                .values()
                                .filter(|city| city.owner == owner)
                                .filter(|city| {
                                    city.queue.iter().any(|item| {
                                        matches!(item, Item::Project { project } if project == target)
                                    })
                                })
                                .count() as f64
                        };
                        let own_queued = queued(pid);
                        let rival_queued = g
                            .players
                            .iter()
                            .filter(|player| {
                                player.id != pid
                                    && player.alive
                                    && player.is_major()
                            })
                            .map(|player| queued(player.id))
                            .sum::<f64>();
                        let aligned = match strategy {
                            GrandStrategy::Science => {
                                target.contains("launch_")
                                    || target.contains("laser_station")
                                    || target == "exoplanet_expedition"
                            }
                            GrandStrategy::Conquest | GrandStrategy::Recovery => {
                                target.contains("nuclear")
                                    || matches!(target, "manhattan_project" | "operation_ivy")
                            }
                            GrandStrategy::Diplomacy => target == "carbon_recapture",
                            _ => false,
                        };
                        match (outcome, aligned) {
                            ("A", true) => 300.0 + 160.0 * own_queued,
                            ("A", false) => 65.0 + 180.0 * own_queued,
                            ("B", true) => {
                                -220.0 + 140.0 * rival_queued - 180.0 * own_queued
                            }
                            ("B", false) => {
                                25.0 + 140.0 * rival_queued - 180.0 * own_queued
                            }
                            _ => 0.0,
                        }
                    }
                    "global_energy_treaty" => {
                        let queued = |owner: usize| {
                            g.cities
                                .values()
                                .filter(|city| city.owner == owner)
                                .filter(|city| {
                                    city.queue.iter().any(|item| {
                                        matches!(item, Item::Building { building } if building == target)
                                    })
                                })
                                .count() as f64
                        };
                        let own_queued = queued(pid);
                        let rival_queued = g
                            .players
                            .iter()
                            .filter(|player| {
                                player.id != pid
                                    && player.alive
                                    && player.is_major()
                            })
                            .map(|player| queued(player.id))
                            .sum::<f64>();
                        let preferred = match strategy {
                            GrandStrategy::Science | GrandStrategy::Diplomacy => {
                                "nuclear_power_plant"
                            }
                            GrandStrategy::Conquest | GrandStrategy::Recovery => "coal_power_plant",
                            _ => "oil_power_plant",
                        };
                        match (outcome, target) {
                            ("B", candidate) if candidate == preferred => {
                                270.0 + 160.0 * own_queued
                            }
                            ("B", _) => 90.0 + 160.0 * own_queued,
                            ("A", "coal_power_plant") if strategy == GrandStrategy::Diplomacy => {
                                180.0 + 120.0 * rival_queued - 180.0 * own_queued
                            }
                            ("A", candidate) if candidate == preferred => {
                                -180.0 + 120.0 * rival_queued - 180.0 * own_queued
                            }
                            ("A", _) => 35.0 + 120.0 * rival_queued - 180.0 * own_queued,
                            _ => 0.0,
                        }
                    }
                    "deforestation_treaty" => {
                        let owned_copies = |owner: usize| {
                            g.cities
                                .values()
                                .filter(|city| city.owner == owner)
                                .flat_map(|city| city.owned_tiles.iter())
                                .filter(|position| {
                                    g.map.tiles[*position].feature.as_deref() == Some(target)
                                })
                                .count() as f64
                        };
                        let own_copies = owned_copies(pid);
                        let rival_copies = g
                            .players
                            .iter()
                            .filter(|player| {
                                player.id != pid
                                    && player.alive
                                    && player.is_major()
                            })
                            .map(|player| owned_copies(player.id))
                            .sum::<f64>();
                        match outcome {
                            "B" => {
                                65.0
                                    + 35.0 * own_copies
                                    + if strategy == GrandStrategy::Expansion {
                                        90.0
                                    } else {
                                        0.0
                                    }
                            }
                            "A" if strategy == GrandStrategy::Culture && target == "forest" => {
                                165.0 + 5.0 * (own_copies + rival_copies)
                            }
                            "A" => 20.0 + 5.0 * rival_copies - 20.0 * own_copies,
                            _ => 0.0,
                        }
                    }
                    _ => 0.0,
                };
                base + observed(choice) * 35.0
            };
            score(left)
                .partial_cmp(&score(right))
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| right.cmp(left))
        })
    }

    /// Prefer an available low-Grievance casus belli. If none is ready, a
    /// major rival is denounced and the campaign waits for Formal War rather
    /// than opening with a Surprise War. The sole exception is a rival already
    /// on the brink of victory, where five setup turns can lose the game.
    /// City-states cannot be denounced and therefore remain direct targets.
    /// A rival whose faith the Domination army counters, with its spreaders
    /// already working our land, is answered by a Surprise War: only war
    /// lets our soldiers condemn them, and a Formal War waits five turns
    /// after the denouncement. Live King civvis-20261001T022028Z had ten
    /// Brazilian Apostles and three Missionaries around our cities from turn
    /// 130 while we were at peace with Brazil until turn 144, and Brazil won
    /// on religion at 147.
    pub(super) fn faith_counter_spreaders_at_home(
        &self,
        g: &Game,
        pid: usize,
        target: usize,
    ) -> bool {
        g.players[target].religion.is_some()
            && self.domination_counter_target(g, pid, target)
            && g.units.values().any(|unit| {
                unit.owner == target
                    && g.rules.units[unit.kind].class == "religious"
                    && (g.map.get(unit.pos).is_some_and(|tile| {
                        tile.owner_city
                            .and_then(|cid| g.cities.get(&cid))
                            .is_some_and(|city| city.owner == pid)
                    }) || g
                        .player_city_ids(pid)
                        .iter()
                        .any(|cid| g.wdist(g.cities[cid].pos, unit.pos) <= 3))
            })
    }

    /// The opening a war on `target` starts with: a casus belli, a surprise
    /// war, or the denouncement that licenses a Formal War. Under
    /// `declaration-needs-a-capture` a declaration on a major is held
    /// (`None`) unless the soldiers in reach forecast a capture; see
    /// `advanced/declaration_needs_a_capture.rs`. A denouncement is never
    /// held.
    pub(super) fn preferred_war_opening(
        &self,
        g: &Game,
        pid: usize,
        target: usize,
    ) -> Option<Action> {
        let opening = self.preferred_war_opening_ungated(g, pid, target)?;
        let declares = matches!(
            opening,
            Action::DeclareWar { .. } | Action::DeclareWarWithCasusBelli { .. }
        );
        if declares && self.declaration_lacks_a_capture(g, pid, target) {
            return None;
        }
        // `napoleon-war-needs-its-objective`: a war on a major needs a city
        // our army is sized for. `false` with the gene off. See
        // `advanced/napoleon_maxims.rs`.
        if declares && self.napoleon_holds_the_declaration(g, pid, target) {
            return None;
        }
        // Maxims XXXI and XIX. `false` with the genes off. See
        // `advanced/napoleon_campaign.rs`.
        if declares && self.napoleon_waits_to_declare(g, pid, target) {
            return None;
        }
        Some(opening)
    }

    /// [`Self::preferred_war_opening`] without the capture gate: the road of
    /// the faith wars, whose point is the spreaders rather than a city.
    pub(super) fn preferred_war_opening_ungated(
        &self,
        g: &Game,
        pid: usize,
        target: usize,
    ) -> Option<Action> {
        let legal = g.legal_actions_within(pid, ActionFamilies::DIPLOMACY);
        let casus_belli = legal
            .iter()
            .filter_map(|action| match action {
                Action::DeclareWarWithCasusBelli {
                    player,
                    casus_belli,
                } if *player == target => {
                    let grievance_cost = match casus_belli.as_str() {
                        "reconquest_war" | "protectorate_war" | "liberation_war" => 0,
                        "golden_age_war" => 25,
                        "holy_war" | "colonial_war" | "retribution_war" | "ideological_war" => 50,
                        "territorial_war" => 75,
                        // Formal War is the baseline. This branch is also a
                        // conservative fallback if another legal profile is
                        // added without teaching the planner its cost.
                        _ => 100,
                    };
                    Some((grievance_cost, casus_belli, action))
                }
                _ => None,
            })
            .min_by_key(|(cost, name, _)| (*cost, *name))
            .map(|(_, _, action)| action.clone());
        if casus_belli.is_some() {
            return casus_belli;
        }

        let surprise = legal.iter().find_map(|action| match action {
            Action::DeclareWar { player } if *player == target => Some(action.clone()),
            _ => None,
        });
        if g.players[target].is_minor {
            return surprise;
        }

        // A final exoplanet launch and a religious match point are both
        // irreversible victory clocks. They already interrupt strategic
        // planning before 90%, so waiting five turns for a Formal War here
        // would make the counter-campaign start after the game can end.
        let urgent = self.urgent_victory_threat(g, target)
            || self.faith_counter_spreaders_at_home(g, pid, target)
            // See `match_point_spreaders_at_home` (`religious-match-point-defence`).
            || self.match_point_spreaders_at_home(g, pid, target);
        let denounced = g.players[pid]
            .denounced_until
            .get(&target)
            .is_some_and(|until| *until > g.turn);
        if !urgent && !denounced {
            return legal.iter().find_map(|action| match action {
                Action::Denounce { player } if *player == target => Some(action.clone()),
                _ => None,
            });
        }
        // See `favor_spares_surprise`: with Favor at stake the urgent war is
        // a Formal War too, unless its clock is nearly out.
        let spared = urgent && self.favor_spares_surprise(g, pid, target);
        if urgent && !spared {
            surprise
        } else if spared && !denounced {
            legal.iter().find_map(|action| match action {
                Action::Denounce { player } if *player == target => Some(action.clone()),
                _ => None,
            })
        } else {
            // The denouncement is active but its five-turn preparation period
            // has not elapsed, so preserve the army and wait for Formal War.
            None
        }
    }

    pub(super) fn staged_campaign_units(
        &self,
        g: &Game,
        pid: usize,
        target: usize,
        objective: Pos,
    ) -> Vec<u32> {
        g.player_unit_ids(pid)
            .into_iter()
            .filter(|uid| {
                let unit = &g.units[uid];
                let spec = &g.rules.units[unit.kind];
                spec.class == "military"
                    && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
                    && (spec.is_melee_capable() || spec.has_ranged_attack())
                    && unit.hp as f64 > self.base.w.withdraw_hp
                    && self.campaign_staging_position(g, pid, target, *uid, objective, unit.pos)
            })
            .collect()
    }

    pub(super) fn campaign_staged_for_war(
        &self,
        g: &Game,
        pid: usize,
        target: usize,
        objective: Pos,
        committed_domination: bool,
    ) -> bool {
        let units = self.staged_campaign_units(g, pid, target, objective);
        let has_capturer = units
            .iter()
            .any(|uid| g.rules.units[g.units[uid].kind].is_melee_capable());
        let ratio = self.local_strength_ratio(g, pid, &units, &[target], objective);
        // The 3–5 ring is a useful launch check, but closed borders can keep
        // the last taker just outside it while shooters are already waiting.
        // Hami stayed unwalled for over thirty turns in a live King game:
        // three shooters stood on the ring and a full-health Man-at-Arms was
        // seven tiles away, yet the declaration waited until Mongolia opened
        // the war for us. Allow that short final march only against an open
        // city and only when the staged firepower dominates locally.
        let capturer_close_behind = committed_domination
            && !has_capturer
            && units.len() >= 3
            && ratio >= 1.60
            && g.city_at(objective)
                .is_some_and(|cid| g.cities[&cid].owner == target && g.cities[&cid].wall_hp <= 0)
            && g.player_unit_ids(pid).into_iter().any(|uid| {
                let unit = &g.units[&uid];
                let spec = &g.rules.units[unit.kind];
                spec.class == "military"
                    && spec.is_melee_capable()
                    && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
                    && unit.hp >= 70
                    && g.unit_strength(unit, false) >= 30.0
                    && (6..=8).contains(&g.wdist(unit.pos, objective))
            });
        let formation_ready = units.len() >= 3 || (units.len() >= 2 && ratio >= 1.60);
        let minimum_ratio = if committed_domination { 0.90 } else { 1.05 };
        formation_ready && (has_capturer || capturer_close_behind) && ratio + 1e-9 >= minimum_ratio
    }

    /// Return the cheapest city-state that an idle Envoy pool can take once a
    /// peace with `other` ends the Suzerain-derived war.
    ///
    /// Envoys run before diplomacy. Any pool that remains here therefore
    /// survived the ordinary positive-placement pass; this is a bridge-only
    /// way to turn that deliberately banked remainder into an immediate
    /// city-state investment. A direct city-state war does not qualify: peace
    /// with its Suzerain would not make Envoys legal there.
    fn banked_envoy_reclaim_after_peace(
        &self,
        g: &Game,
        pid: usize,
        other: usize,
        plan: &StrategicPlan,
    ) -> Option<(usize, i64)> {
        if !self.bank_envoys {
            return None;
        }
        let held = g.players.get(pid)?.envoys_free;
        let active_campaign = plan.target_player == Some(other);
        let hostile_suzerain = g
            .players
            .get(other)
            .is_some_and(|player| player.alive && player.is_major());
        if held <= 0 || active_campaign || !hostile_suzerain {
            return None;
        }

        g.players
            .iter()
            .filter(|minor| {
                minor.alive
                    && minor.is_city_state()
                    && g.has_met(pid, minor.id)
                    && g.is_at_war(pid, minor.id)
                    && !g.at_war.contains(&(pid.min(minor.id), pid.max(minor.id)))
                    && g.suzerain_of(minor.id) == Some(other)
            })
            .filter_map(|minor| {
                let ours = g.envoys_at(pid, minor.id);
                let rival = g
                    .players
                    .iter()
                    .filter(|player| player.id != pid && player.alive && player.is_major())
                    .map(|player| g.envoys_at(player.id, minor.id))
                    .max()
                    .unwrap_or_default();
                let needed = (3_i64.max(rival.saturating_add(1)) - ours).max(1);
                (held >= needed).then_some((minor.id, needed))
            })
            .min_by_key(|(minor, needed)| (*needed, *minor))
    }

    pub(super) fn vote_in_congress(&self, g: &mut Game, pid: usize, strategy: GrandStrategy) {
        // A calibrated rival chair's World Leader ballot comes first, so no
        // later writer replaces it. See `diplomacy/host_world_leader.rs`.
        self.cast_host_world_leader_ballot(g, pid);
        self.cast_modeled_match_point_veto(g, pid);
        if let Some(session) = g.congress_session_for(pid) {
            if self.diplomat_budgets_congress_active(g, strategy) {
                self.diplomat_budget_congress_votes(g, pid, strategy, &session);
                return;
            }
            let resolved_closing_ballot = self.fund_modeled_closing_ballot(g, pid, &session);
            for resolution in session.resolutions {
                if resolution.ballots.contains_key(&pid)
                    || (resolved_closing_ballot && resolution.id == "world_leader")
                {
                    continue;
                }
                // A dedicated evaluation may reserve the finish for a
                // specific victory. In a tournament every major must
                // predict a result, even when pursuing another victory.
                let free_vote = self.victory_target.is_some()
                    && self.victory_target != Some(VictoryTarget::Diplomacy)
                    && Game::competition_voted_on(&resolution.id).is_none()
                    && g.emergency_proposal_for_resolution(&resolution.id)
                        .is_none();
                let wr_v2_native = resolution.id == "world_religion"
                    && self.world_religion_v2_native_override(g, pid, strategy);
                if free_vote
                    && !wr_v2_native
                    && (!self.tournament_ballots || !g.host_observed.is_empty())
                {
                    continue;
                }
                if let Some(choice) = self.congress_choice(g, pid, &resolution, strategy) {
                    let votes = if wr_v2_native {
                        self.world_religion_v2_vote_count(g, pid, strategy, &choice)
                            .unwrap_or_else(|| {
                                if free_vote {
                                    1
                                } else {
                                    self.congress_ballot_size(g, pid, strategy)
                                }
                            })
                    } else if free_vote {
                        1
                    } else {
                        self.congress_ballot_size(g, pid, strategy)
                    };
                    think!(self.journal(), Diplomacy, Decision,
                           "Voting {} on {}", plain(&choice), plain(&resolution.id);
                           "{votes} vote{} behind it, on the {} plan",
                           if votes == 1 { "" } else { "s" }, strategy.as_str());
                    let _ = g.apply(
                        pid,
                        &Action::CongressVote {
                            resolution: Name::new(&resolution.id),
                            choice,
                            votes,
                        },
                    );
                }
            }
        }
    }

    pub(super) fn advanced_diplomacy(&mut self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        // `recovery-peace-waits`: the current Recovery spell. See
        // `one_war::recovery_peace_ready`.
        if plan.strategy == GrandStrategy::Recovery {
            self.recovery_since.get_or_insert(g.turn);
        } else {
            self.recovery_since = None;
        }
        // `religious-seat-dedicates-to-the-evangelists`: a Religion seat takes
        // Exodus of the Evangelists first; any Dedication left is the ordinary
        // chooser's. See `advanced/religious_seat_dedicates_to_the_evangelists.rs`.
        self.dedicate_to_the_evangelists(g, pid);
        if self.golden_dedication_serves_the_conquest {
            let age = g.players[pid].age.clone();
            for dedication in
                crate::ai::choose_conquest_dedications(g, pid, self.base.w.dedication_choice)
            {
                think!(self.journal(), Diplomacy, Decision,
                       "Dedicating the {age} age to {}", dedication.as_str();
                       "golden-dedication-serves-the-conquest: the Golden half a conquest \
                        spends first, ahead of the alphabetical Exodus of the Evangelists");
            }
        } else {
            crate::ai::choose_dedications(g, pid, self.base.w.dedication_choice);
        }
        // Nobody is left to befriend in a final war. See `last_civ_standing`.
        if !last_civ_standing::fights_the_final_war(g, pid) {
            self.propose_protective_friendship(g, pid);
        }
        let incoming: Vec<u32> = g
            .pending_deals
            .iter()
            .filter(|deal| deal.to == pid && deal.expires >= g.turn)
            .map(|deal| deal.id)
            .collect();
        for deal_id in incoming {
            let Some((accept, peace, worth, from)) = g
                .pending_deals
                .iter()
                .find(|deal| deal.id == deal_id)
                .map(|deal| {
                    let worth = self.incoming_deal_value(g, pid, deal, plan);
                    let pins_objective = deal.peace
                        && (
                            // `air-surge-2`: the wing's own front, as for our
                            // own offers, unless it has stalled
                            // (`stalled-surge-takes-the-peace`). See
                            // `air_surge_holds_front`.
                            (self.air_surge_holds_front(g, pid, deal.from)
                                && self
                                    .stalled_surge_front(g, pid, deal.from, plan)
                                    .is_none())
                            // `faith-war-before-the-flip`: see
                            // `advanced/faith_war_before_the_flip.rs`.
                            || (deal.peace
                                && self.faith_war_keeps_the_war(g, pid, deal.from))
                            // See `advanced/culture_leader_war.rs`.
                            || (deal.peace
                                && self.culture_leader_war_is_kept(g, pid, deal.from))
                            // `open-city-is-the-objective`: see
                            // `advanced/open_city_objective.rs`.
                            || (deal.peace
                                && self.open_city_keeps_the_war(g, pid, deal.from))
                            // See `advanced/landing_siege_keeps_the_war.rs`.
                            || (deal.peace
                                && self.landing_siege_keeps_the_war(g, pid, deal.from))
                            || self.team_siege_keeps_the_war(g, pid, deal.from)
                        );
                    // `edge-unit-rushes-from-the-capital`: the rush takes no
                    // friendship from the owner of its target (any major
                    // before a city is named) and no peace from the rival
                    // its war is pressing. `false` off the rush. See
                    // `advanced/edge_unit_takes_the_soft_city.rs`.
                    let rush_refuses =
                        self.edge_rush_refuses_deal(g, deal.from, deal.friendship, deal.peace);
                    let affordable = g.players[pid].gold >= deal.request_gold + deal.request_gpt
                        && (deal.request_gpt <= 0.0
                            || deal.request_gpt <= g.available_deal_gpt(pid) + 1e-9);
                    (
                        affordable && worth >= 0.0 && !pins_objective && !rush_refuses,
                        deal.peace,
                        worth,
                        deal.from,
                    )
                })
            else {
                continue;
            };
            if peace && !accept && self.faith_war_keeps_the_war(g, pid, from) {
                self.journal_faith_war_keeps(g, pid, from, true);
            }
            if peace && !accept && self.open_city_keeps_the_war(g, pid, from) {
                self.journal_open_city_keeps_the_war(g, pid, from, true);
            }
            if peace && !accept && self.landing_siege_keeps_the_war(g, pid, from) {
                self.journal_landing_siege(g, pid, from, true);
            }
            if self.journal().wants(crate::reasoning::Level::Decision) {
                let who = g
                    .players
                    .get(from)
                    .map(|player| player.civ.clone())
                    .unwrap_or_else(|| format!("player {from}"));
                let kind = if peace { "peace offer" } else { "deal" };
                think!(self.journal(), Diplomacy, Decision,
                       "{} {who}'s {kind}", if accept { "Accepting" } else { "Refusing" };
                       "worth {worth:+.0} to the {} plan", plan.strategy.as_str());
            }
            let action = if accept {
                Action::AcceptDeal { deal: deal_id }
            } else {
                Action::RejectDeal { deal: deal_id }
            };
            if g.apply(pid, &action).is_ok() && accept && peace {
                // An accepted peace offer is the negotiated equivalent of
                // MakePeace: remember the stand-down so this AI does not
                // redeclare as soon as the mandatory treaty expires.
                self.peace_until = g.turn.saturating_add(30);
                self.major_war_since = None;
                self.note_post_peace_treaty(g, pid, from);
            }
        }
        self.vote_in_congress(g, pid, plan.strategy);
        self.call_special_session(g, pid, plan.strategy);
        let denied_partner = plan.target_player.filter(|target| {
            plan.strategy == GrandStrategy::Conquest
                || g.is_at_war(pid, *target)
                || self.rival_victory_pressure(g, *target).progress >= 78
        });
        // A peace treaty is a hard block on `start_war`, so while one holds the
        // campaign target cannot be attacked and withholding trade from it buys
        // nothing — it only forfeits the value, and the chance to load the
        // rival up with contracts that the next declaration cancels. The
        // relationship denials below are deliberately left in place: an
        // Alliance or a Friendship is the one thing that would make the war
        // itself illegal when the treaty lapses.
        let denied_trade_partner =
            denied_partner.filter(|target| g.peace_treaty_until(pid, *target).is_none());
        // `foreign-site-buys-the-open-border` reads what the trade slot did.
        let log_before_trade = g.log.len();
        self.strategic_bilateral_trade(g, pid, denied_trade_partner, plan.strategy);
        // `science-threat-denial`: a science threat is denounced, on the
        // same primitive. See `advanced/science_threat_denial.rs`.
        if let Some(rival) = self.science_threat_denunciation(g, pid) {
            think!(self.journal(), Diplomacy, Decision,
                   "Denouncing {}", g.players[rival].civ;
                   "their space race is a science threat");
        }
        // `foreign-site-buys-the-open-border`: on the six-turn trade slot of
        // a turn this seat bought passage for a stranded Great Person, every
        // alliance desk below waits. The live host opens one alliance
        // session a batch and holds every purchase beside it
        // (`hold_deals_beside_an_alliance`): a Research Alliance asked of
        // Georgia every turn kept Mead's grant off the host for good
        // (civvis-t7-20261127T075243Z t132-t150). See
        // `advanced/foreign_site_open_border.rs`.
        let site_passage_bought = self.foreign_site_passage_bought(g, pid, log_before_trade);
        // `coalition_before_war_2`: an alliance with a neighbour of the war
        // desk's target, ahead of the stock cadence. See
        // `advanced/coalition.rs`.
        if !site_passage_bought {
            self.coalition_alliance_step(g, pid);
        }
        // `military-alliance-shield-2`: a Military Alliance with the empire
        // fighting our enemy or the neighbour at our border. On a turn it
        // asks, the stock ask waits: the live host opens one alliance
        // session a batch (`hold_deals_beside_an_alliance`), and a held ask
        // would still be remembered as a refusal. See
        // `advanced/military_alliance_shield.rs`.
        let shield_asked = !site_passage_bought
            && self.military_alliance_shield_step(g, pid, plan, denied_partner);
        // `research-alliance-first` runs inside `propose_strategic_alliance`:
        // the kind, the cadence, the ranking's science term and the partner
        // bar. See `advanced/research_alliance.rs`.
        if !shield_asked && !site_passage_bought {
            self.propose_strategic_alliance(g, pid, plan, denied_partner);
        }
        // `embassy-finds-the-capital`: an Embassy to a rival whose original
        // capital we have never seen, the plan's target first; the stock
        // cadence below opens no second session on a turn it sends one. See
        // `advanced/embassy_capital.rs`.
        let embassy_sent = self.embassy_finds_the_capital_step(g, pid, plan.target_player);
        // Relationship mechanics must be part of a strategic AI turn too.
        // Send one mission to the best non-hostile major, preferring the
        // Embassy that supersedes a prior Delegation. This mirrors the basic
        // controller's cadence but uses the plan-aware relationship score.
        if !embassy_sent && (g.turn % 8 == pid as u32 % 8 || self.mission_cadence_due(g, pid)) {
            let mission = g
                .players
                .iter()
                .filter(|other| {
                    other.id != pid
                        && other.alive
                        && other.is_major()
                        && g.has_met(pid, other.id)
                        && !g.is_at_war(pid, other.id)
                        && !g.denounced_active(pid, other.id)
                        && !g.denounced_active(other.id, pid)
                        && Some(other.id) != denied_partner
                        && g.players[pid]
                            .grievances
                            .get(&other.id)
                            .copied()
                            .unwrap_or(0.0)
                            < 50.0
                        // `delegations-reach-every-rival`: skip a rival that
                        // already hosts our mission or was just asked.
                        && self.mission_partner_open(g, pid, other.id)
                })
                .max_by(|left, right| {
                    g.relationship_opinion(pid, left.id)
                        .total_cmp(&g.relationship_opinion(pid, right.id))
                        .then(right.id.cmp(&left.id))
                })
                .and_then(|partner| {
                    let embassy_ready = g.players[pid]
                        .civics
                        .contains(&crate::name!("diplomatic_service"))
                        && g.players[pid].gold >= 25.0
                        && !g
                            .diplomatic_mission_to(pid, partner.id)
                            .is_some_and(|mission| mission.kind == "embassy");
                    if embassy_ready {
                        Some(Action::SendEmbassy { player: partner.id })
                    } else if g.players[pid].gold >= 10.0
                        && g.diplomatic_mission_to(pid, partner.id).is_none()
                    {
                        Some(Action::SendDelegation { player: partner.id })
                    } else {
                        None
                    }
                });
            if let Some(action) = mission {
                let _ = g.apply(pid, &action);
                self.record_mission_ask(g, &action);
            }
        }
        let my_power = g.military_power(pid);
        let rivals: Vec<usize> = g
            .players
            .iter()
            .filter(|p| p.id != pid && p.alive && !p.is_barbarian && g.has_met(pid, p.id))
            .map(|p| p.id)
            .collect();
        self.peace_offers.clear();
        self.peace_routed.clear();
        self.peace_asks_city.clear();
        self.religious_interception_war = self
            .religious_interception_war
            .filter(|(rival, _)| g.is_at_war(pid, *rival));
        // `faith-war-before-the-flip`: see
        // `advanced/faith_war_before_the_flip.rs`.
        self.faith_war_track(g, pid);
        self.culture_leader_war_track(g, pid);
        for other in &rivals {
            // Nothing ends the war a world plays out to its last
            // civilization, so nobody asks.
            if g.fight_to_the_last(pid, *other) {
                continue;
            }
            // `air-surge-2`: the Domination wing's own front. See
            // `AdvancedAi::air_surge_holds_front`.
            // `stalled-surge-takes-the-peace`: a surge war that has stalled
            // is no longer the wing's front, and is itself a peace clause.
            // `None` with the gene off. See
            // `advanced/stalled_surge_takes_the_peace.rs`.
            let stalled_surge = self.stalled_surge_front(g, pid, *other, plan);
            let air_front = self.air_surge_holds_front(g, pid, *other) && stalled_surge.is_none();
            let siege_grace = self.domination_siege_has_grace(g, pid, *other);
            let fatigued = self.major_war_since.is_some_and(|started| {
                g.turn.saturating_sub(started) >= 24
                    && g.turn.saturating_sub(self.last_campaign_progress) >= 12
            }) && !self.domination_siege_is_progressing(g, pid, *other, plan)
                && !self.domination_siege_train_mobilizing(g, pid, *other, plan)
                && !self.domination_front_crushed(g, pid, *other)
                && !siege_grace;
            let peace_pending = g.pending_deals.iter().any(|deal| {
                deal.peace
                    && ((deal.from == pid && deal.to == *other)
                        || (deal.from == *other && deal.to == pid))
                    && deal.expires >= g.turn
            });
            let envoy_reclaim = self.banked_envoy_reclaim_after_peace(g, pid, *other, plan);
            // `war-policy-via-board`: the `0.62` "outmatched" term becomes
            // "no Siege row against them is feasible AND the tide is
            // against us (or an urgent Defend row is unserved for three
            // turns)"; every other term stands. See
            // `advanced/war_policy.rs`.
            let policy_peace = self.war_policy_peace(g, pid, *other);
            let religious_interception = self.religious_interception_holds_war(g, pid, *other);
            let interception_handoff =
                self.religious_interception_handoff_peace(g, pid, *other, plan);
            // `faith-war-before-the-flip`: the gene's war has done its work.
            let faith_war_exit = self.faith_war_exit_peace(g, pid, *other, plan);
            let outmatched = if self.war_policy_via_board {
                policy_peace.is_some()
            } else {
                my_power < g.military_power(*other) * 0.62
            };
            // `the-giant-gets-the-peace-offer`: the war we are losing outright
            // is offered peace too. See `advanced/giant_peace.rs`.
            let giant_peace = self.giant_gets_the_peace_offer_from(g, pid, *other);
            let outmatched = outmatched || giant_peace;
            // An explicit Science seat has no offensive use for a war it did
            // not appoint. Let a threatened city seek a truce before the
            // ordinary power threshold, but let the other side decide.
            let science_defensive_peace = self.victory_target == Some(VictoryTarget::Science)
                && plan.strategy != GrandStrategy::Conquest
                && plan.threatened_city.is_some()
                && my_power < g.military_power(*other) * 0.85
                && g.peace_available_at(pid, *other).is_none();
            // `unchosen-war-takes-the-first-peace`: the turn this rival
            // declared a war the expansion cannot afford, once the host will
            // sign. `None` with the gene off. See `advanced/unchosen_war_peace.rs`.
            let unchosen_peace = self.unchosen_war_peace_since(g, pid, *other, plan);
            // `score-seat-takes-what-pays` (graded): we took the city we went
            // for and no second paying city of theirs stands in reach. `false`
            // with the graded versions off. See
            // `advanced/score_takes_what_pays.rs`.
            let score_take_peace = self.score_take_peace_due(g, pid, *other);
            let home_front_truce = self.home_front_truce_city(g, pid, *other, plan);
            if g.is_at_war(pid, *other)
                && !g.emergency_war_pair(pid, *other)
                && !g.players[*other].is_minor
                && !peace_pending
                && !religious_interception
                // See `last_capital_war_kept`.
                && !self.last_capital_war_kept(g, pid, *other)
                && (outmatched
                    // The wing's front rides out a Recovery reading. An
                    // unfought surge stands itself down after two in a row
                    // (`AIR_SURGE_RECOVERY_LIMIT`); a fought one keeps its
                    // war unless the outmatched clause above fires.
                    // A home emergency does not buy peace with the rival a
                    // Domination seat is countering or has at its mercy.
                    // Live King civvis-20261003T093332Z (game 30) offered
                    // Brazil "this is not the war the recovery plan is
                    // fighting" at turn 121, at 661 power against 391, and
                    // declared on it again at 122.
                    || (plan.strategy == GrandStrategy::Recovery
                        && plan.target_player != Some(*other)
                        && !siege_grace
                        && !air_front
                        && !(self.active_victory_target(g) == Some(VictoryTarget::Domination)
                            && (self.domination_counter_target(g, pid, *other)
                                || self.domination_capital_prey(g, pid, *other)))
                        // Nor with the only land road to the target. See
                        // `war_holds_the_road`.
                        && !self.war_holds_the_road(g, pid, *other)
                        // Nor a war we are winning when the Recovery plan
                        // fights no other. See `recovery_keeps_the_war`.
                        && !self.recovery_keeps_the_war(g, pid, *other, plan)
                        // Nor on a Recovery that has not stood. See
                        // `recovery_peace_ready`.
                        && self.recovery_peace_ready(g))
                    || (self.religion_sues_peace
                        && plan.strategy == GrandStrategy::Religion
                        && !air_front)
                    || (!air_front
                        && fatigued
                        // See `stalled_peace_spares`.
                        && !self.stalled_peace_spares(g, pid, *other)
                        && g.player_city_ids(*other).len() > 1)
                    // Neither banked envoys nor a finished religious
                    // interception is worth the wing's front either.
                    || (envoy_reclaim.is_some() && !air_front)
                    || (interception_handoff && !air_front)
                    || faith_war_exit
                    || science_defensive_peace
                    || unchosen_peace.is_some()
                    || score_take_peace
                    || home_front_truce.is_some()
                    || stalled_surge.is_some())
                && !self.team_siege_keeps_the_war(g, pid, *other)
            {
                // `peace-waits-for-the-host-minimum`: no offer to a war
                // declared on us before the host signs any; the bridge's
                // retry window would spend it. `None` with the gene off. See
                // `advanced/unchosen_war_peace.rs`.
                if let Some(age) = self.young_war_peace_waits(g, pid, *other) {
                    if self.journal().wants(crate::reasoning::Level::Decision) {
                        think!(self.journal(), Diplomacy, Decision,
                               "Holding the peace offer to {}", g.players[*other].civ;
                               "peace-waits-for-the-host-minimum: their war on us is {age} turn(s) old and the host signs none before {}; an ask now would hold the next one five turns",
                               g.standard_duration(super::unchosen_war_peace::PEACE_HOST_MINIMUM_STANDARD));
                    }
                    continue;
                }
                // `faith-war-before-the-flip`: no peace with the founder of
                // the gene's war while a city of ours is still being
                // converted to its faith, unless our cities are falling.
                // `false` with the gene off. See
                // `advanced/faith_war_before_the_flip.rs`.
                if self.faith_war_keeps_the_war(g, pid, *other) {
                    self.journal_faith_war_keeps(g, pid, *other, false);
                    continue;
                }
                // See `advanced/culture_leader_war.rs`.
                if self.culture_leader_war_is_kept(g, pid, *other) {
                    continue;
                }
                // `open-city-is-the-objective`: no peace while an open city
                // of theirs is ours to take within a few turns, unless our
                // cities are falling, we are outmatched, or the one-war rule
                // makes it for the victory counter, a settled capital or a
                // rout. `false` with the gene off. See
                // `advanced/open_city_objective.rs`.
                if !science_defensive_peace && self.open_city_keeps_the_war(g, pid, *other) {
                    self.journal_open_city_keeps_the_war(g, pid, *other, false);
                    continue;
                }
                // Nor while a siege is forecast to take a city of theirs. See
                // `advanced/landing_siege_keeps_the_war.rs`.
                if !science_defensive_peace && self.landing_siege_keeps_the_war(g, pid, *other) {
                    self.journal_landing_siege(g, pid, *other, false);
                    continue;
                }
                // `prey-war-is-kept`: no peace with prey unless our cities
                // are falling or the one-war rule makes it for the victory
                // counter or a settled capital. Prey never outmatches us on
                // power, and the war board's "no siege is feasible" peace
                // (which `outmatched` reads under `war-policy-via-board`) is
                // the stall the gene keeps. `false` with the gene off. See
                // `advanced/prey_war_is_kept.rs`.
                if !science_defensive_peace && self.prey_war_is_kept_with(g, pid, *other) {
                    self.journal_prey_war_is_kept(g, pid, *other);
                    continue;
                }
                self.peace_offers.insert(*other);
                if policy_peace.is_some() {
                    self.census.war_policy_peace_offers += 1;
                }
                // Tribute needs a rout or a breached home city with an
                // observed taker. Other reasons still give white peace,
                // including an ordinary board-policy offer in an even war.
                // Under `war-policy-via-board` (live default), restore rout
                // classification whenever `giant_peace` fires or we are
                // severely outmatched (`<0.62x`) while cities are falling, a
                // founded city is already held by the rival, or the board's
                // peace clause fired against a >=2.5x rival.
                let rival_holds_our_city = g
                    .cities
                    .values()
                    .any(|city| city.owner == *other && city.original_owner == pid);
                let board_routed = self.war_policy_via_board
                    && (giant_peace
                        || (my_power < g.military_power(*other) * 0.62
                            && (Self::our_cities_falling(g, pid)
                                || rival_holds_our_city
                                || ((outmatched || unchosen_peace.is_some())
                                    && g.military_power(*other) >= 2.5 * my_power.max(1.0)))));
                if (!self.war_policy_via_board && outmatched)
                    || board_routed
                    || home_front_truce.is_some()
                {
                    self.peace_routed.insert(*other);
                    if self.battlefront_observation {
                        self.post_peace_stronger_wars.insert(*other);
                    }
                }
                // `peace-asks-a-city`: a white offer made from strength asks
                // the rival to cede a town. See `PEACE_CITY_ASK_RATIO`. Not
                // on `unchosen-war-takes-the-first-peace`'s offer, which
                // exists to end the war.
                if unchosen_peace.is_none()
                    && home_front_truce.is_none()
                    && self.peace_asks_city_from_strength(g, pid, *other)
                {
                    self.peace_asks_city.insert(*other);
                }
                if self.journal().wants(crate::reasoning::Level::Decision) {
                    let their_power = g.military_power(*other);
                    let because = if let Some((minor, needed)) = envoy_reclaim {
                        format!(
                            "the plan has no campaign there and {needed} banked Envoy{} can immediately take {} after the Suzerain war ends",
                            if needed == 1 { "" } else { "s" },
                            g.players[minor].civ
                        )
                    } else if let Some(city) = home_front_truce {
                        format!(
                            "a local capturer threatens {} while a second war is open",
                            g.cities[&city].name
                        )
                    } else if let Some(age) = stalled_surge {
                        format!(
                            "stalled-surge-takes-the-peace: the air surge declared this war {age} turns ago and the campaign has not advanced in {} turns",
                            g.turn.saturating_sub(self.last_campaign_progress)
                        )
                    } else if outmatched {
                        policy_peace
                            .clone()
                            .unwrap_or_else(|| "outmatched".to_string())
                    } else if let Some(since) = unchosen_peace {
                        format!(
                            "unchosen-war-takes-the-first-peace: they declared at turn {since}, no siege of ours against them is feasible and we hold {} of the {} cities we want",
                            g.player_city_ids(pid).len(),
                            plan.desired_cities
                        )
                    } else if plan.strategy == GrandStrategy::Recovery {
                        "this is not the war the recovery plan is fighting".to_string()
                    } else if self.religion_sues_peace && plan.strategy == GrandStrategy::Religion {
                        "the religion plan cannot spread into a war".to_string()
                    } else if interception_handoff {
                        "the religious interception is over and another city is ready for a conquest campaign".to_string()
                    } else if faith_war_exit {
                        "faith-war-before-the-flip: no spreader of its faith has stood at our cities for five turns and no city of ours is converting".to_string()
                    } else if score_take_peace {
                        "score-seat-takes-what-pays: we took the city we went for and no second paying city of theirs stands in reach".to_string()
                    } else {
                        "the war has stalled".to_string()
                    };
                    think!(self.journal(), Diplomacy, Decision,
                           "Offering peace to {}", g.players[*other].civ;
                           "{because}: {my_power:.0} power against their {their_power:.0}");
                }
                // A live peace order is only an offer. The host may refuse it
                // or require tribute, so its next exported war state must end
                // the war. The report above emits the offer without letting
                // this speculative pass turn the army's threat field off.
                if pid == crate::game::MIRRORED_SEAT && !g.host_observed.is_empty() {
                    continue;
                }
                // Peace between majors is bilateral, including a threatened
                // Science defender's offer. In self-play 20261009733945,
                // India unilaterally ended Byzantium's active invasion twice.
                // Keep the war, defensive planning and history intact until
                // the other side accepts a deal, as in the live bridge.
                // When offering peace from clear military superiority on an
                // even turn, extract gold reparations from the defeated
                // rival's treasury; odd turns fall back to white peace so
                // wars never stall if reparations are declined.
                let (request_gold, request_gpt) = self.peace_reparations_ask(
                    g,
                    pid,
                    *other,
                    unchosen_peace.is_some(),
                    home_front_truce.is_some(),
                );
                let (give_gold, give_gpt) = self.peace_tribute_offer(g, pid, *other);
                if g.apply(
                    pid,
                    &Action::ProposeDeal {
                        player: *other,
                        give_gold,
                        give_gpt,
                        request_gold,
                        request_gpt,
                        open_borders: false,
                        friendship: false,
                        peace: true,
                        alliance: None,
                    },
                )
                .is_ok()
                    && request_gpt > 0.0
                {
                    think!(
                        self.journal(),
                        Diplomacy,
                        Decision,
                        "Requesting {request_gold:.0} Gold + {request_gpt:.0} GPT reparations from {}",
                        g.players[*other].civ;
                        "peace-request-gpt: {my_power:.0} power vs their {:.0}; extracting recurring Gold over {} turns",
                        g.military_power(*other),
                        g.diplomatic_deal_turns()
                    );
                }
            }
        }
        // The host can keep an eliminated major alive and at war. That war
        // still matters tactically, but cannot veto a new capital campaign.
        let major_wars = self.one_war_enemies(g, pid).len();
        if major_wars > 0
            && matches!(
                plan.strategy,
                GrandStrategy::Conquest | GrandStrategy::Recovery
            )
        {
            // The levy leaves the held upgrade bills behind.
            let floor = self.purchase_upkeep_floor(g, pid, 0.0);
            self.base.levy_city_state_military(g, pid, true, floor);
        }
        // A visible spreader can supply an immediate religious counter even
        // when the founder's cities have not yet been discovered.
        if self.religious_interception_opening(g, pid) {
            return;
        }
        // `faith-strike-wipes-the-spreaders`: the war on a rival faith on the
        // turn several of its spreaders can be condemned at once. The turn's
        // one declaration. See `advanced/faith_strike.rs`.
        if self.faith_strike_opening(g, pid) {
            return;
        }
        // The war on a stronger rival that is winning by Culture. The turn's one
        // declaration. See `advanced/culture_leader_war.rs`.
        if self.culture_leader_war_opening(g, pid) {
            return;
        }
        // `faith-war-before-the-flip`: a defensive war on a founder whose
        // spreaders work our cities before our majority flips. The turn's one
        // declaration. See `advanced/faith_war_before_the_flip.rs`.
        if self.faith_war_before_the_flip_opening(g, pid) {
            return;
        }
        // See `opportunistic_war`: close a raid that has paid, or open one on
        // a prize the board exposes this turn. A declaration here is the
        // turn's one declaration.
        // `first-capital-strikes-the-open-window`: no new raid while the first
        // capital's window stands. `false` with the gene off.
        if self.opportunistic_war_diplomacy(g, pid, plan) {
            return;
        }
        // `score-seat-takes-what-pays`: the war for a Score seat's paying
        // city, once its takers stand there. The turn's one declaration.
        // `false` with the gene off. See `advanced/score_takes_what_pays.rs`.
        if self.score_take_opening(g, pid, plan) {
            return;
        }
        // `city_campaign`: a campaign whose every city is ours offers peace,
        // the way the raid closes when it has paid. See
        // `advanced/city_campaign.rs`.
        self.city_campaign_diplomacy(g, pid);
        // See `culture_embargo_target`: the turn's one declaration, on a
        // culture race at match point whose cities we have not found.
        if self.culture_embargo_war(g, pid) {
            return;
        }
        // See `air_surge_diplomacy_target` (`air-surge-2`): while the surge
        // beelines and arms, a lane seat assesses no rival, so without this
        // fallback the Arm-phase denounce below was unreachable and the
        // declaration paid the whole Formal-War clock after the wing was
        // ready.
        // See `second_front_waits_for_the_front`: a faith counter is declared
        // on while the plan, and the army, stay on the front's siege.
        // See `second_front_displaced` (`blocker-becomes-the-target`): a
        // second front the plan's running war displaced is declared on here
        // too.
        // A fresh two-sortie Culture package owns its narrow air opening.
        // It rechecks home, treasury, readiness and legality before the war.
        if self.open_culture_air_interception(g, pid, plan) {
            return;
        }
        let Some(target) = plan
            .target_player
            .or_else(|| self.air_surge_diplomacy_target())
        else {
            return;
        };
        // The air surge owns the declaration for its own objective. It
        // consumes the turn's one war-opening decision even when it
        // deliberately holds for the wing.
        if self.air_surge_opening(g, pid, target) {
            return;
        }
        let emergency_target = g
            .emergency_objective(pid)
            .is_some_and(|objective| objective.target == target);
        // `launched-racer-yields-the-capital`: the racer past its launch
        // holding the capital that completes Domination. Taking it wins
        // first, and nothing else stops a launched Expedition, so neither the
        // running war, the treasury nor the staging holds it. `false` with
        // the gene off. See `advanced/launched_racer.rs`.
        let launched_finish = self
            .launched_racer_finish(g, pid)
            .is_some_and(|(rival, _)| rival == target);
        if plan.strategy != GrandStrategy::Conquest
            // `faith-war-is-no-front`: a running faith war is not the war
            // that holds this declaration.
            || (!self
                .without_faith_war(g, pid, self.one_war_enemies(g, pid))
                .is_empty()
                && !launched_finish)
            || g.turn < 35
            || g.turn < self.peace_until
            || g.player_city_ids(pid).len() < 2
            || g.is_at_war(pid, target)
            || (!emergency_target && !self.campaign_target_legal(g, pid, target))
        {
            return;
        }
        let target_power = g.military_power(target);
        let close_enough = plan
            .target_city
            .and_then(|cid| g.cities.get(&cid))
            .is_some_and(|target_city| {
                Self::city_within_declaration_range(g, pid, target_city.pos)
                        || self.denial_reaches_far(g, pid, target, target_city.pos)
                        // See `capital_prey_reaches_far`.
                        || self.capital_prey_reaches_far(g, pid, target, target_city.pos)
            });
        let committed_domination = self.victory_target == Some(VictoryTarget::Domination);
        // An army that has reached the enemy border is the only practical
        // answer to a rival's terminal clock.  Keep the normal power margin
        // for elective wars, but do not discard a staged denial force merely
        // because it is outnumbered: when the threat is already at the same
        // threshold that authorizes a Surprise War, waiting for superiority
        // guarantees that the rival gets the final uncontested turns.
        let urgent_denial = self.urgent_victory_threat(g, target);
        // See `faith_counter_due`: a faith taking our cities is answered by the
        // war itself, like the religious match point below.
        let faith_counter_due = self.faith_counter_due(g, pid, target);
        // `war-policy-via-board`: the board's Siege bill staged on the
        // objective's ring, no other major war, every Defend row served —
        // in place of the campaign bill and the empire ratio. `None` with the gene off. See `advanced/war_policy.rs`.
        let policy = self.war_policy_declaration(g, pid, target, plan);
        if matches!(policy, Some(Err(_))) {
            self.census.war_policy_declarations_held += 1;
        }
        // See `one_war::COUNTER_WAR_POWER_FLOOR`: against a faith, urgency
        // waives the war ratio but not the floor under it, and a staged bill
        // does not stand in for it either. `faith-war-at-match-point`: never
        // against a founder whose faith stands at match point against us; see
        // `advanced/faith_war_at_match_point.rs`.
        let below_counter_floor = self.counter_floor_holds(g, pid, target, urgent_denial);
        // See `urgent_denial_has_the_edge`: under the gene an urgent clock
        // waives the war ratio and the edge only at 1.5 times the rival's
        // steady power; short of it the declaration holds like an elective war.
        let urgent_edge = self.urgent_denial_has_the_edge(g, pid, target);
        if close_enough && urgent_denial && !urgent_edge {
            think!(self.journal(), Military, Detail,
                   "Holding the urgent denial on {}", g.players[target].civ;
                   "our {my_power:.0} against their {:.0} steady (< {:.1}×): an urgent war short of the edge was routed in G175 and staged wars under 1.5 times routed 13 of 17 on October 4-5",
                   self.steady_rival_power(g, target), one_war::DECLARATION_EDGE_RATIO);
        }
        let urgent_waiver = urgent_denial && urgent_edge;
        // `launcher-war-ignores-the-edge`: a racer past its Moon and short of
        // the launch is fought from 0.8 times its steady power, staged or
        // not; its pads are raided, not besieged. `false` with the gene off.
        // See `advanced/launcher_war.rs`.
        let launcher_ready =
            launched_finish || (!below_counter_floor && self.launcher_war_opens(g, pid, target));
        // See `racer_blocker_front` (`racer-blocker-declares`): the army
        // already stands at the border the war opens, and the blocker has
        // passed the version-2 edge, so no staged siege or Board bill is
        // asked of it.
        let road_opening = self.racer_blocker_front(g, pid) == Some(target);
        let ready = !below_counter_floor
            && (urgent_waiver
                || faith_counter_due
                || road_opening
                || if let Some(verdict) = &policy {
                    verdict.is_ok()
                } else if let Some(campaign) = self.campaign_launch_ready(g, pid, target, plan) {
                    // `city_campaign`: the city's own bill on the staging ring,
                    // spare included, in place of the empire ratio. See
                    // `advanced/city_campaign.rs`.
                    campaign
                } else if committed_domination {
                    my_power >= target_power * 0.85 && my_power >= 30.0
                } else {
                    my_power > target_power * 1.32 + 12.0
                });
        let staged = plan
            .target_city
            .and_then(|city| g.cities.get(&city))
            .is_some_and(|city| {
                self.campaign_staged_for_war(g, pid, target, city.pos, committed_domination)
            });
        // `declaration-waits-for-the-breaker`: a staged army is not staged
        // for a walled city until a breaker stands on its ring. See
        // `siege_train::declaration_breaker_at_hand`.
        // `racer-blocker-declares`: a war on the racer's road blocker is
        // read at the blocker's city on the road -- its walls, its breach,
        // its first strike -- not at the running war's objective the plan
        // keeps. `None` with the gene off. See `advanced/silent_counter.rs`.
        let racer_road = self
            .racer_blocker_objective(g, pid)
            .filter(|(blocker, _)| *blocker == target)
            .map(|(_, city)| city);
        let objective = racer_road
            .or(plan.target_city)
            .and_then(|city| g.cities.get(&city))
            .map(|city| (city.id, city.pos));
        let breaker_absent = self.declaration_waits_for_the_breaker
            && objective.is_some_and(|(city, _)| !self.declaration_breaker_at_hand(g, pid, city));
        // `declaration-waits-for-the-breach`: a walled objective also waits
        // until the force by it could breach it — the siege's own entry test
        // read before the war rather than after it. It joins the breaker's
        // hold, so the same patience and the same exemptions apply: an
        // urgent denial, a faith counter or a rush is never held, and a war
        // declared on us never passes here. See
        // `siege_train::declaration_breach_reading`.
        let breach_reading = if self.declaration_waits_for_the_breach {
            objective.and_then(|(city, _)| self.declaration_breach_reading(g, pid, city))
        } else {
            None
        };
        let breach_short = breach_reading.is_some_and(|(turns, endurance, _)| {
            turns > endurance * siege_train::DECLARATION_BREACH_SHARE
        });
        let breaker_missing = breaker_absent || breach_short;
        // `racer-blocker-declares`: the road war answers an urgent racer, as
        // an urgent denial does, and opens passage rather than a siege, so
        // the blocker's walls do not hold it either.
        let holdable = breaker_missing
            && staged
            && !urgent_denial
            && !faith_counter_due
            && racer_road.is_none();
        let breaker_held = self.declaration_hold_patience(
            g,
            objective.map(|(_, pos)| pos),
            breaker_missing,
            holdable,
        );
        if breaker_held && breach_short && !breaker_absent {
            if let (Some(city), Some((turns, endurance, guns))) = (
                objective.and_then(|(city, _)| g.cities.get(&city)),
                breach_reading,
            ) {
                think!(self.journal(), Military, Detail,
                       "Holding the declaration on {} for the breach", g.players[target].civ;
                       "{} stands behind {} walls; the force within {} tiles reads {turns:.1} turns \
                        against {endurance:.1} endurance with {guns} gun(s) fit — a war opened now \
                        gives it the turns to raise the next tier",
                       city.name, city.wall_hp, siege_train::MUSTER_BREACH_FAR;
                       city.pos);
            }
        } else if breaker_held {
            if let Some(city) = objective.and_then(|(city, _)| g.cities.get(&city)) {
                think!(self.journal(), Military, Detail,
                       "Holding the declaration on {} for a wall-breaker", g.players[target].civ;
                       "{} stands behind {} walls and no siege gun, ram or tower of ours is on its ring; \
                        a war opened now gives it the turns to raise the next tier",
                       city.name, city.wall_hp;
                       city.pos);
            }
        }
        let staged = staged && !breaker_held;
        // The Culture clock may expire before capture units reach the ring.
        // A concrete, safe Theater Square sortie can start denial meanwhile.
        let air_ready = !staged && self.urgent_culture_air_opening_ready(g, pid, target, plan);
        // A religious match point is countered by the war itself: Apostles
        // and Inquisitors may condemn the founder's units only at war, and the
        // army pillages its Holy Sites on the way. It need not wait for a
        // siege bill. Live King civvis-20261003T113755Z read "the army has not
        // finished staging" at turns 145-150 at 578-602 power against 210-362
        // while Khmer Buddhism took our cities, and lost at 153.
        let urgent_religion_counter = urgent_denial
            && self.active_victory_target(g) == Some(VictoryTarget::Domination)
            && self.rival_victory_pressure(g, target).strategy == GrandStrategy::Religion
            && my_power >= target_power;
        // See `faith_counter_has_the_edge`: under the gene the urgent counter
        // needs the edge too, as `faith_counter_due` already does.
        let faith_edge = self.faith_counter_has_the_edge(g, pid, target);
        if close_enough && urgent_religion_counter && !faith_edge {
            think!(self.journal(), Military, Detail,
                   "Holding the faith counter on {}", g.players[target].civ;
                   "{my_power:.0} power against their steady {:.0}: a counter war short of {:.1} times their power took no city in October 4-5's three",
                   self.steady_rival_power(g, target), one_war::DECLARATION_EDGE_RATIO);
        }
        let religion_counter_ready = (urgent_religion_counter && faith_edge) || faith_counter_due;
        // See `culture_counter_due`.
        let culture_counter_ready = !staged && self.culture_counter_due(g, pid, target);
        // See `overwhelming_power_declares`: at that ratio the war itself
        // writes the Siege row that brings the army to the ring.
        // `declaration-waits-for-the-breach`: see `hold_bars_the_unstaged_paths`.
        let unstaged_open = !self.hold_bars_the_unstaged_paths(breaker_held);
        let overwhelming_ready = !staged
            && unstaged_open
            && objective
                .is_some_and(|(_, pos)| self.overwhelming_power_declares(g, pid, target, pos));
        let road_opening_ready = !staged && unstaged_open && road_opening;
        // `unwalled-target-declares-into-the-strike`: an offensive
        // declaration on an objective with no walls waits, on its own
        // patience, until units that can strike it this turn would take
        // FIRST_STRIKE_SHARE of its health — the rival buys walls on its
        // first turn at war. Counters and denials are never held.
        let first_strike = if self.unwalled_target_declares_into_the_strike
            && !urgent_denial
            && !faith_counter_due
        {
            objective.and_then(|(city, _)| {
                let health = f64::from(g.cities.get(&city)?.hp);
                self.first_strike_blows(g, pid, city)
                    .map(|blows| (blows, health))
            })
        } else {
            None
        };
        let offensive = staged || overwhelming_ready || road_opening_ready;
        let strike_short = close_enough
            && ready
            && offensive
            && first_strike
                .is_some_and(|(blows, health)| blows < health * siege_train::FIRST_STRIKE_SHARE);
        let strike_held =
            self.first_strike_hold_patience(g, objective.map(|(_, pos)| pos), strike_short);
        if strike_held {
            if let (Some(city), Some((blows, health))) = (
                plan.target_city.and_then(|city| g.cities.get(&city)),
                first_strike,
            ) {
                think!(self.journal(), Military, Detail,
                       "Holding the declaration on {} for a first-turn strike", g.players[target].civ;
                       "{} has no walls; the units that can strike it this turn bring {blows:.0} of its \
                        {health:.0} health, under {:.0}% — a war opened now gives it a turn to buy walls",
                       city.name, siege_train::FIRST_STRIKE_SHARE * 100.0;
                       city.pos);
            }
        }
        let staged = staged && !strike_held;
        let overwhelming_ready = overwhelming_ready && !strike_held;
        let road_opening_ready = road_opening_ready && !strike_held;
        let opens = close_enough
            && ((ready
                && (staged
                    || air_ready
                    || religion_counter_ready
                    || culture_counter_ready
                    || overwhelming_ready
                    || road_opening_ready))
                || launcher_ready);
        if opens
            && !launcher_ready
            && !self.declaration_has_production_parity(
                g,
                pid,
                target,
                objective.map(|(_, pos)| pos),
            )
        {
            return;
        }
        if opens {
            // `coalition_before_war_2`: invite the target's neighbours to a
            // joint war first, and hold while an answer is due. See
            // `advanced/coalition.rs`. A launcher war does not wait on it.
            if !launcher_ready && self.coalition_invites_before_declaring(g, pid, target) {
                return;
            }
            // `launcher-war-ignores-the-edge`: a denouncement's five turns
            // are five turns of launches; the launcher war opens by surprise.
            let opening = match self.preferred_war_opening(g, pid, target) {
                // `launched-racer-yields-the-capital`: no denouncement's five
                // turns either; see `advanced/launched_racer.rs`.
                Some(Action::Denounce { .. }) | None if launched_finish => {
                    self.launched_racer_opening(g, pid, target, my_power)
                }
                Some(Action::Denounce { .. }) | None if launcher_ready => {
                    self.launcher_war_opening(g, pid, target, my_power)
                }
                opening => opening,
            };
            if let Some(action) = opening {
                let denounce_first = matches!(action, Action::Denounce { .. });
                // `score-seat-keeps-friends`: no denouncement of our own on a
                // Score seat, but on the campaign's own target.
                if denounce_first && self.score_friends_hold_the_denouncement(g, target) {
                    think!(self.journal(), Diplomacy, Decision,
                        "Not denouncing {}", g.players[target].civ;
                        "score-seat-keeps-friends: a denouncement ends the friendship that keeps \
                         the peace, and the Score seat's own campaign does not name them");
                    return;
                }
                if denounce_first && self.journal().wants(crate::reasoning::Level::Strategy) {
                    // The opening is a denouncement; the war is the Formal War
                    // it licenses five turns on. Say so: the line used to read
                    // "Declaring war" while only the denouncement was sent.
                    think!(self.journal(), Military, Strategy,
                    "Denouncing {} before the war", g.players[target].civ;
                    "{my_power:.0} power against their {target_power:.0}; a Formal War opens once the denouncement's five turns have passed");
                } else if self.journal().wants(crate::reasoning::Level::Strategy) {
                    let casus = match &action {
                        Action::DeclareWarWithCasusBelli { casus_belli, .. } => {
                            format!(" under a {} casus belli", plain(casus_belli))
                        }
                        _ => String::new(),
                    };
                    let racer_reason: String;
                    let readiness = if air_ready {
                        "a ready aircraft can disrupt the rival's Theater Square immediately"
                    } else if culture_counter_ready {
                        "the war ends the open borders and trade route that carry their tourism to us while the army stages"
                    } else if !staged && religion_counter_ready {
                        // The religion counter declares without a staged
                        // siege; the line read "staged" for 41 of 71 such
                        // October 4-5 declarations with 0-2 bodies on the ring.
                        "the war lets the army condemn the faith taking our cities, before any siege is staged"
                    } else if overwhelming_ready {
                        "an overwhelming army needs no staged siege: the war writes the Siege row that brings it to the ring"
                    } else if let Some((_, racer, pressure)) = self
                        .racer_road_blocker(g, pid)
                        .filter(|(blocker, _, _)| *blocker == target)
                    {
                        // See `racer_road_blocker` (`racer-blocker-declares`).
                        let at = objective
                            .and_then(|(city, _)| g.cities.get(&city))
                            .map(|city| format!(" at {}", city.name))
                            .unwrap_or_default();
                        racer_reason = format!(
                            "racer-blocker-declares: they shut the only land road to {} ({} {}%, urgent), and the war opens it{at}",
                            g.players[racer].civ,
                            pressure.strategy.as_str(),
                            pressure.progress
                        );
                        racer_reason.as_str()
                    } else if road_opening_ready {
                        // See `closed_border_front` (`closed-border-blocker-declares`).
                        "its closed borders have held our siege's march three turns at half our power or under, and the war opens the road"
                    } else if launched_finish && !staged {
                        // See `launched_racer_finish`.
                        "launched-racer-yields-the-capital: its Exoplanet Expedition is launched and it holds the last capital Domination needs, so taking that capital wins first"
                    } else if launcher_ready && !staged {
                        // See `launcher_war_opens`.
                        "launcher-war-ignores-the-edge: past its Moon with a pad standing, the war raids its pads rather than besieging a city"
                    } else {
                        "the army is staged within reach of the first objective"
                    };
                    think!(self.journal(), Military, Strategy,
                    "Declaring war on {}", g.players[target].civ;
                    "{my_power:.0} power against their {target_power:.0}, {readiness}{casus}{}",
                    if urgent_denial {
                        ", and they are close enough to winning that waiting loses it"
                    } else {
                        ""
                    });
                }
                self.base.war_eve_liquidation(g, pid, &action);
                if g.apply(pid, &action).is_ok() {
                    self.air_surge_join_declared_war(g, pid, target);
                }
            }
        } else if self.journal().wants(crate::reasoning::Level::Detail) {
            // Not opening a war is a decision too, and the observer cannot see
            // it any other way: an army that sits still for thirty turns looks
            // identical to one with no plan.
            let blocker = if !close_enough {
                "no city of theirs is within 18 tiles of one of mine".to_string()
            } else if below_counter_floor {
                format!(
                    "the counter-war floor requires {:.0}% of the leader's power",
                    one_war::COUNTER_WAR_POWER_FLOOR * 100.0
                )
            } else if !ready {
                match &policy {
                    Some(Err(reason)) => reason.clone(),
                    _ => "the army is not strong enough yet".to_string(),
                }
            } else {
                "the army has not finished staging".to_string()
            };
            think!(self.journal(), Military, Detail,
                   "Holding off war with {}", g.players[target].civ;
                   "{blocker}; {my_power:.0} power against their {target_power:.0}");
        }
    }

    /// The live bank is a reserve for discovery, not an unlimited vault. Keep
    /// its normal floor small, but preserve the exact price of the cheapest
    /// city-state that a negotiated Suzerain peace could immediately reclaim.
    ///
    /// Production and Envoy allocation run before diplomacy, so the pool must
    /// retain the option until that pass decides whether the peace is
    /// acceptable. Keep this check local: the recently shipped peace helper is
    /// deliberately left intact rather than mechanically refactored here.
    pub(super) fn banked_envoy_liquidity_reserve(&self, g: &Game, pid: usize) -> i64 {
        if !self.bank_envoys {
            return 0;
        }
        // A campaign that names the hostile Suzerain deliberately keeps that
        // war: `banked_envoy_reclaim_after_peace` will not offer it away just
        // to reclaim the city-state. Such a minor cannot justify holding more
        // than the ordinary discovery reserve. Keep this eligibility check
        // local, alongside the other reserve-specific checks, rather than
        // weakening the campaign-protection contract in the peace helper.
        let campaign_owns_suzerain = |suzerain| {
            self.plan
                .as_ref()
                .is_some_and(|plan| plan.target_player == Some(suzerain))
        };
        let reclaim = g
            .players
            .iter()
            .filter_map(|minor| {
                if !minor.alive
                    || !minor.is_city_state()
                    || !g.has_met(pid, minor.id)
                    || !g.is_at_war(pid, minor.id)
                    || g.at_war.contains(&(pid.min(minor.id), pid.max(minor.id)))
                {
                    return None;
                }
                let suzerain = g.suzerain_of(minor.id)?;
                let owner = g.players.get(suzerain)?;
                if suzerain == pid
                    || !owner.alive
                    || !owner.is_major()
                    || campaign_owns_suzerain(suzerain)
                {
                    return None;
                }
                let ours = g.envoys_at(pid, minor.id);
                let rival = g
                    .players
                    .iter()
                    .filter(|player| player.id != pid && player.alive && player.is_major())
                    .map(|player| g.envoys_at(player.id, minor.id))
                    .max()
                    .unwrap_or_default();
                Some((3_i64.max(rival.saturating_add(1)) - ours).max(1))
            })
            .min()
            .unwrap_or_default();
        BANKED_ENVOY_LIQUIDITY_RESERVE.max(reclaim)
    }

    /// Nobel Peace scores Favor generated while its host clock is live. A
    /// suzerainty is therefore a new per-turn Favor stream, not merely the
    /// generic city-state yield the envoy scorer already prices.
    ///
    /// Credit only a route the current envoy pool can finish. The placements
    /// all occur in this action loop, so the new suzerainty starts paying on
    /// the next turn; divide that one concrete stream across the ordinary
    /// Envoys still required, which keeps every step toward the same immediate
    /// outcome valuable without inventing future Influence or Envoys.
    fn nobel_peace_suzerain_score_value(&self, g: &Game, pid: usize, envoys_needed: i64) -> i64 {
        if envoys_needed <= 0 || g.players[pid].envoys_free < envoys_needed {
            return 0;
        }
        (self.nobel_peace_favor_score_value(g, pid, g.suzerain_diplomatic_favor_per_turn(pid), 1.0)
            / envoys_needed as f64)
            .round() as i64
    }

    /// How many envoy orders the live bridge sends this turn. The planning
    /// board places no more than that, so it never counts influence the host
    /// was not asked for. Headless play has no cap.
    pub fn set_envoy_order_budget(&mut self, placements: Option<usize>) {
        self.envoy_order_budget = placements;
    }

    pub(super) fn advanced_envoys(
        &self,
        g: &mut Game,
        pid: usize,
        strategy: GrandStrategy,
        denied_rival: Option<usize>,
    ) {
        let liquidity_reserve = self.banked_envoy_liquidity_reserve(g, pid);
        let mut placed = 0usize;
        let budget = self.envoy_order_budget.unwrap_or(usize::MAX);
        while g.players[pid].envoys_free > 0 && placed < budget {
            let target = g
                .players
                .iter()
                .filter(|minor| g.can_send_envoy(pid, minor.id))
                .map(|minor| {
                    let mine = g.envoys_at(pid, minor.id);
                    let rival = g
                        .players
                        .iter()
                        .filter(|p| !p.is_minor && !p.is_barbarian && p.id != pid)
                        .map(|p| g.envoys_at(p.id, minor.id))
                        .max()
                        .unwrap_or(0);
                    let needed = (3_i64.max(rival + 1) - mine).max(1);
                    let kind = g.cs_type(&minor.civ);
                    let alignment = match (strategy, kind) {
                        (GrandStrategy::Science, "scientific") => 10,
                        (GrandStrategy::Culture, "cultural") => 10,
                        (GrandStrategy::Religion, "religious") => 12,
                        (GrandStrategy::Diplomacy, _) => 10,
                        (GrandStrategy::Conquest, "militaristic") => 10,
                        (GrandStrategy::Expansion, "trade") => 8,
                        (_, "trade") => 4,
                        _ => 2,
                    };
                    let unique_alignment = match (strategy, minor.civ.as_str()) {
                        (GrandStrategy::Science, "Geneva") => 14,
                        (GrandStrategy::Science | GrandStrategy::Conquest, "Hattusa") => 11,
                        (GrandStrategy::Science | GrandStrategy::Culture, "Stockholm") => 10,
                        (GrandStrategy::Conquest, "Kabul") => 14,
                        (GrandStrategy::Conquest | GrandStrategy::Expansion, "Carthage") => 10,
                        (GrandStrategy::Expansion | GrandStrategy::Recovery, "Mohenjo-Daro") => 11,
                        (GrandStrategy::Religion, "Yerevan") => 15,
                        (GrandStrategy::Religion | GrandStrategy::Culture, "Kandy") => 12,
                        (GrandStrategy::Expansion | GrandStrategy::Recovery, "Zanzibar") => 11,
                        (_, "Zanzibar") if g.players[pid].civ == "Aztec" => 12,
                        (
                            GrandStrategy::Science
                            | GrandStrategy::Culture
                            | GrandStrategy::Conquest
                            | GrandStrategy::Expansion,
                            "Auckland",
                        ) => 9,
                        (
                            GrandStrategy::Religion
                            | GrandStrategy::Conquest
                            | GrandStrategy::Recovery,
                            "Valletta",
                        ) => 13,
                        (GrandStrategy::Culture, "Vilnius") => 14,
                        (_, "Stockholm" | "Zanzibar" | "Auckland" | "Valletta") => 5,
                        _ => 2,
                    };
                    let already_secure = g.suzerain_of(minor.id) == Some(pid) && mine > rival + 1;
                    let overfunded_uncontested = self.bank_envoys && already_secure && mine >= 6;
                    let shared_from_partner = g.suzerain_of(minor.id).is_some_and(|leader| {
                        leader != pid
                            && g.alliance_with(pid, leader).is_some_and(|alliance| {
                                alliance.kind == "economic" && alliance.level >= 3
                            })
                    });
                    let type_bonus_value = g
                        .next_envoy_type_bonus(pid, minor.id)
                        .map(|(envoys, yields)| {
                            (self.yield_value(yields, strategy) * 14.0 / envoys as f64).round()
                                as i64
                        })
                        .unwrap_or(0);
                    let denial = denied_rival
                        .is_some_and(|leader| g.suzerain_of(minor.id) == Some(leader))
                        as i64
                        * 140;
                    // The amortised type bonus dips at exactly one envoy: a
                    // fresh city-state buys its level-1 yields for a single
                    // envoy, while one already opened needs two more before it
                    // pays again. With the suzerainty itself priced at zero,
                    // the cheapest step is always to open a city-state the seat
                    // will never finish -- which is what a 20.5-envoy, 0.66-
                    // suzerainty census looks like from the inside. This term
                    // rises as the seat closes on the floor (180, then 90, then
                    // 180 at one away) instead of falling.
                    let suzerain_prize =
                        if self.price_the_suzerainty && g.suzerain_of(minor.id) != Some(pid) {
                            SUZERAIN_PRIZE / needed
                        } else {
                            0
                        };
                    let nobel_peace_suzerain_prize = if g.suzerain_of(minor.id) != Some(pid) {
                        self.nobel_peace_suzerain_score_value(g, pid, needed)
                    } else {
                        0
                    };
                    // `coalition_before_war_2`: the city-state's place next to
                    // the war desk's target. See `advanced/coalition.rs`.
                    let coalition = self.coalition_city_state_bonus(g, pid, minor.id, needed);
                    let score = (alignment + unique_alignment) * 10
                        + type_bonus_value
                        + denial
                        + suzerain_prize
                        + nobel_peace_suzerain_prize
                        + coalition
                        - needed * 7
                        - if overfunded_uncontested {
                            UNCONTESTED_POST_TIER_ENVOY_PENALTY
                        } else {
                            already_secure as i64 * 80
                        }
                        - shared_from_partner as i64 * 300;
                    let score = if self.envoy_building_dividends {
                        let ours = g.suzerain_of(minor.id) == Some(pid);
                        let suzerain_mult_bonus = if !shared_from_partner {
                            self.envoy_suzerain_multiplier_bonus(g, pid, minor.id, strategy)
                        } else {
                            0.0
                        };
                        let price = |(placements, count, yields): (i64, i64, Yields)| {
                            let economic = self.yield_value(yields, strategy) * 14.0;
                            let capture = !ours && count >= 3 && count > rival;
                            let defend = ours && mine == rival + 1 && count > mine;
                            // A rival's delegation does not tax Library or
                            // University income. Identity, denial and the
                            // unique prize pay only on a reachable takeover
                            // or defense, and a shared prize is not bought twice.
                            let political = if (capture || defend) && !shared_from_partner {
                                ((alignment + unique_alignment) * 10
                                    + if capture {
                                        denial
                                            + (suzerain_prize
                                                + nobel_peace_suzerain_prize
                                                + coalition)
                                                * needed
                                    } else {
                                        0
                                    }) as f64
                                    + suzerain_mult_bonus
                            } else {
                                0.0
                            };
                            ((economic + political) / placements as f64).round() as i64
                        };
                        let dividend = g
                            .envoy_investment_options(pid, minor.id)
                            .into_iter()
                            .map(price)
                            .max();
                        let saved = dividend
                            .unwrap_or(0)
                            .max(self.multi_turn_tier_dividend(g, pid, minor.id, strategy));
                        // `saved-envoys-work-the-takeover`: exactly `saved`
                        // with the gene off.
                        self.saved_envoy_work_score(
                            saved,
                            score,
                            already_secure || shared_from_partner,
                            || {
                                g.envoy_investment_options_within(
                                    pid,
                                    minor.id,
                                    super::saved_envoys_work_the_takeover::SAVED_ENVOY_HORIZON,
                                )
                                .into_iter()
                                .filter(|option| price(*option) > 0)
                                .map(|(placements, _, _)| placements)
                                .min()
                            },
                        )
                    } else {
                        score
                    };
                    (
                        score,
                        std::cmp::Reverse(needed),
                        std::cmp::Reverse(minor.id),
                        minor.id,
                    )
                })
                .max()
                .map(|(score, _, _, id)| (id, score));
            let Some((target, score)) = target else {
                break;
            };
            if self.envoy_building_dividends && score <= 0 && !self.saved_envoy_work_chosen(score) {
                think!(self.journal(), Diplomacy, Decision,
                       "Saving envoys for a paying threshold";
                       "{} placements available; no reachable building dividend or worthwhile suzerainty",
                       g.players[pid].envoys_free);
                break;
            }
            // See `bank_envoys`: retain the bounded discovery/reclaim reserve
            // once nothing on the board is worth an Envoy. Any surplus has a
            // productive opportunity cost, so it reinforces the best available
            // city-state instead of accumulating indefinitely. A saved envoy's
            // work encoding is negative by construction and is no such score:
            // `saved-envoys-work-the-takeover` has chosen its place.
            if self.bank_envoys
                && score < 0
                && !self.saved_envoy_work_chosen(score)
                && g.players[pid].envoys_free <= liquidity_reserve
            {
                think!(self.journal(), Diplomacy, Decision,
                       "Banking {} envoy{}", g.players[pid].envoys_free,
                       if g.players[pid].envoys_free == 1 { "" } else { "s" };
                       "the best placement left is {} at {score}: every met city-state is \
                        either securely ours past its paying tier or contested beyond its \
                        worth, so this {liquidity_reserve}-Envoy reserve stays ready for the \
                        next discovery or immediate reclaim",
                       g.players[target].civ);
                break;
            }
            if self.journal().wants(crate::reasoning::Level::Decision) {
                let mine = g.envoys_at(pid, target) + 1;
                let shown = self.saved_envoy_work_shown_score(score);
                if self.saved_envoy_work_chosen(score) {
                    think!(self.journal(), Diplomacy, Decision,
                           "Working toward {} with a saved envoy", g.players[target].civ;
                           "saved-envoys-work-the-takeover: {} placements available and no \
                            paying threshold in reach; the city-state whose next paying step \
                            is nearest gets the envoy instead of the pool",
                           g.players[pid].envoys_free);
                }
                let suzerain = g
                    .suzerain_of(target)
                    .and_then(|leader| g.players.get(leader))
                    .map(|leader| leader.civ.clone());
                let standing = match &suzerain {
                    Some(civ) if *civ == g.players[pid].civ => "already its Suzerain".to_string(),
                    Some(civ) => format!("{civ} holds it"),
                    None => "nobody is its Suzerain".to_string(),
                };
                think!(self.journal(), Diplomacy, Decision,
                       "Sending an envoy to {}", g.players[target].civ;
                       "a {} city-state worth {shown} to the {} plan; {standing}, \
                        this makes {mine} envoy{}",
                       g.cs_type(&g.players[target].civ), strategy.as_str(),
                       if mine == 1 { "" } else { "s" });
            }
            if g.apply(pid, &Action::SendEnvoy { player: target }).is_err() {
                break;
            }
            placed += 1;
            if self.coalition_city_state_bonus(g, pid, target, 1) > 0 {
                *g.players[pid]
                    .counters
                    .entry("coalition:envoys".to_string())
                    .or_insert(0) += 1;
            }
        }
    }

    pub(super) fn advanced_spies(&mut self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        self.spy_orders_until.retain(|_, until| *until > g.turn);
        // The host's report outranks the blind mirror's window: a Spy idle
        // on a later turn than its order has finished or lost that order.
        // See `advanced/spy_patience_reads_the_host.rs`.
        self.release_spent_spy_patience(g);
        let patience_before = self.spy_orders_until.clone();
        // `science-threat-denial`: the threat model walks every rival's
        // cities, so it is read once for the whole pass rather than per
        // candidate city or per candidate mission. Both are empty when the
        // gene is off. See `advanced/science_threat_denial.rs`.
        let denial_pads = self.science_denial_pad_cities(g, pid);
        let denial_seats = self.science_threat_seats(g, pid);
        let culture_spy_threats = self.culture_trade_threats(g, pid);
        let culture_heist_cities: BTreeSet<u32> =
            if culture_spy_threats.is_empty() {
                BTreeSet::new()
            } else {
                let mut cities = BTreeSet::new();
                for &rival in &culture_spy_threats {
                    if g.players[rival].great_work_pieces.is_empty() {
                        continue;
                    }
                    for (&cid, works) in g.housed_great_works(rival).iter() {
                        if g.cities.get(&cid).is_some_and(|c| {
                            c.districts.contains_key(crate::name!("theater_square"))
                        }) && works.iter().any(|(kind, &count)| {
                            count > 0 && g.can_house_additional_great_work(pid, kind)
                        }) {
                            cities.insert(cid);
                        }
                    }
                }
                cities
            };
        // `science-denial-spy-reads-the-leader`: the leading threat's launch
        // city, which outranks every other posting. `None` when the gene is
        // off.
        let denial_leader = self.science_denial_leading_pad_city(g, pid);
        // `science-denial-every-pad`: the rivals whose every pad is a target,
        // and the cities a spy disrupts those pads from. Both empty with the
        // gene off. See `advanced/science_denial_every_pad.rs`.
        let every_pad_threats = self.every_pad_threats(g, pid);
        let mut every_pads = Self::every_pad_cities(g, pid, &every_pad_threats);
        // …less the pad cities where the host refused us the disruption with
        // the pad standing (the board's tie filing naming the wrong city).
        self.every_pad_drop_refused(g, pid, &mut every_pads);
        // `racer-keeps-the-spies`: the space racers, the one the Spies go to,
        // and the owners whose cities a Spy stays in (every racer and every
        // culture racer). All empty with the gene off. See
        // `advanced/racer_keeps_the_spies.rs`.
        let racer_spy_racers = self.racer_spy_racers(g, pid);
        let racer_spy_leader = Self::racer_spy_leader(g, &racer_spy_racers);
        // `spies-mass-on-the-leading-racer` reads the race's own leader, not
        // the co-leader `denial-spies-cover-every-racer` hands each Spy below:
        // a Spy covering a co-leader is exactly the one it moves.
        let race_leader = racer_spy_leader;
        // `denial-spies-cover-every-racer`: the racers within a project of
        // the lead, best first. Empty with the gene off, and then every Spy
        // answers `racer_spy_leader`. See
        // `advanced/denial_spies_cover_every_racer.rs`.
        let racer_cover = self.racer_cover_co_leaders(g, &racer_spy_racers);
        // `seen-pad-starts-the-denial`: the racers whose seen, standing
        // Spaceports take a Spy, best first, less the pad cities where the
        // host refused us the disruption with the pad standing. Empty with the
        // gene off. See `advanced/seen_pad_starts_the_denial.rs`.
        let mut seen_pad_racers = self.seen_pad_racers(g, pid);
        if !seen_pad_racers.is_empty() {
            let mut seen_pads: BTreeSet<u32> = seen_pad_racers
                .iter()
                .flat_map(|entry| entry.pads.iter().copied())
                .collect();
            self.every_pad_drop_refused(g, pid, &mut seen_pads);
            for entry in &mut seen_pad_racers {
                entry.pads.retain(|cid| seen_pads.contains(cid));
            }
            seen_pad_racers.retain(|entry| !entry.pads.is_empty());
        }
        let ids: Vec<u32> = g
            .spies
            .values()
            .filter(|spy| spy.owner == pid)
            .map(|spy| spy.id)
            .collect();
        let infiltrated_cities: BTreeSet<u32> = g
            .spies
            .values()
            .filter(|spy| spy.owner != pid && spy.captured_by.is_none())
            .filter_map(|spy| {
                spy.city
                    .filter(|city| g.cities.get(city).is_some_and(|city| city.owner == pid))
            })
            .collect();
        let home_defender = ids
            .iter()
            .copied()
            .filter(|spy| {
                g.spies[spy].city.is_some_and(|city| {
                    // A spy outlives the city it was posted to: that city can
                    // be razed while the agent is still assigned there, and
                    // indexing the map for it took the whole server down with
                    // it. The infiltration scan above already reads this the
                    // safe way.
                    g.cities.get(&city).is_some_and(|home| {
                        home.owner == pid
                            && (Self::holds_a_spaceport(g, city)
                                || infiltrated_cities.contains(&city))
                    })
                })
            })
            .min_by_key(|spy| {
                // The pad before another infiltrated city.
                let pad = g.spies[spy]
                    .city
                    .is_some_and(|city| Self::holds_a_spaceport(g, city));
                (!pad, *spy)
            });
        // No Spy of ours at our own Spaceport: one goes. See
        // `advanced/home_counterspy.rs`.
        let guard_post = self.spaceport_guard_post(g, pid, plan, &racer_spy_racers);
        for spy_id in ids {
            // `denial-spies-cover-every-racer`: the co-leader this Spy covers
            // plays the leader's part for it below. `racer_spy_leader` itself
            // with the gene off.
            let racer_spy_leader = Self::racer_cover_target(
                g,
                spy_id,
                racer_spy_leader,
                &racer_cover,
                &[],
                &every_pad_threats,
            );
            // A Spy whose last order is still running is left alone; the
            // rebuilt mirror cannot see the running operation, so without
            // this the same order goes out every turn. See
            // `spy_mission_patience`.
            // `racer-keeps-the-spies`: …unless it stands in a racer's city
            // that is no longer the leader's, running only a Listening Post
            // or Gain Sources. Never taken with the gene off.
            // `seen-pad-starts-the-denial`: …nor one running only a Listening
            // Post or Gain Sources that a racer's seen pad can take. Never
            // taken with the gene off.
            if self.spy_mission_patience
                && self.spy_orders_until.contains_key(&spy_id)
                && !Self::racer_spy_moves_on(
                    g,
                    spy_id,
                    racer_spy_leader,
                    &racer_spy_racers,
                    self.racer_spy_search(),
                )
                && !Self::seen_pad_releases(g, pid, spy_id, &seen_pad_racers)
            {
                continue;
            }
            // `disrupt-waits-for-the-match-point`: no Disrupt Rocketry before
            // the racer's last projects. See `advanced/disrupt_waits_for_the_match_point.rs`.
            let mut legal =
                self.withhold_early_disrupts(g, spy_id, g.legal_spy_actions(pid, spy_id));
            // `disrupt-from-the-first-landing`: journal a disruption this
            // gene alone leaves on the menu. See
            // `advanced/disrupt_from_the_first_landing.rs`.
            self.journal_first_landing_release(g, spy_id, &legal);
            if !g.host_inbound_spy_posts.is_empty() {
                // Both special posts and the fallback scorer choose from this
                // same plan menu. A confirmed inbound Spy is not an available
                // assignment or a unit that can run missions.
                legal.retain(|action| {
                    !matches!(action, Action::AssignSpy { city, .. }
                        if Self::host_spy_inbound(g, pid, *city))
                });
            }
            if legal.is_empty() {
                continue;
            }
            // `denial-spies-cover-every-racer`: …read again against the
            // offers where it stands. Unchanged with the gene off.
            let racer_spy_leader = Self::racer_cover_target(
                g,
                spy_id,
                racer_spy_leader,
                &racer_cover,
                &legal,
                &every_pad_threats,
            );
            // `racer-spies-search-for-the-pad`: a pad found or a city
            // searched where this Spy stands. Never with the gene off.
            self.racer_spy_note_the_search(g, spy_id, racer_spy_leader, &racer_spy_racers, &legal);
            let promotion_priority: &[&str] = match plan.strategy {
                GrandStrategy::Science => &[
                    "technologist",
                    "rocket_scientist",
                    "disguise",
                    "linguist",
                    "quartermaster",
                ],
                GrandStrategy::Culture => &[
                    "cat_burglar",
                    "con_artist",
                    "disguise",
                    "linguist",
                    "surveillance",
                ],
                GrandStrategy::Diplomacy => &[
                    "smear_campaign",
                    "polygraph",
                    "quartermaster",
                    "seduction",
                    "disguise",
                ],
                GrandStrategy::Conquest => &[
                    "license_to_kill",
                    "demolitions",
                    "guerrilla_leader",
                    "covert_action",
                    "ace_driver",
                ],
                _ => &[
                    "quartermaster",
                    "seduction",
                    "con_artist",
                    "technologist",
                    "linguist",
                ],
            };
            if let Some(action) = promotion_priority
                .iter()
                .find_map(|wanted| {
                    legal.iter().find(|action| {
                        matches!(action, Action::PromoteSpy { promotion, .. } if promotion == *wanted)
                    })
                })
                .or_else(|| {
                    legal
                        .iter()
                        .find(|action| matches!(action, Action::PromoteSpy { .. }))
                })
            {
                let _ = g.apply(pid, action);
                continue;
            }
            let current_city = g.spies.get(&spy_id).and_then(|spy| spy.city);
            if Some(spy_id) == home_defender
                && matches!(
                    plan.strategy,
                    GrandStrategy::Science | GrandStrategy::Recovery
                )
                && current_city.is_some_and(|city| g.cities[&city].owner == pid)
            {
                let spaceport = current_city.and_then(|city| {
                    g.cities[&city]
                        .districts
                        .iter()
                        .find_map(|(district, position)| {
                            (g.district_family(*district) == "spaceport").then_some(*position)
                        })
                });
                if let Some(action) = legal
                    .iter()
                    .filter(|action| {
                        matches!(action, Action::SpyMission { mission, .. } if mission == "counterspy")
                    })
                    .max_by_key(|action| match action {
                        Action::SpyMission { target, .. } => {
                            (Some(*target) == spaceport, std::cmp::Reverse(*target))
                        }
                        _ => unreachable!(),
                    })
                {
                    let _ = g.apply(pid, action);
                    self.spy_orders_until.insert(
                        spy_id,
                        g.turn + g.standard_duration(SPY_MISSION_ORDER_PATIENCE),
                    );
                    continue;
                }
            }
            if let Some(action) =
                guard_post
                    .filter(|(guard, _)| *guard == spy_id)
                    .and_then(|(_, post)| {
                        legal.iter().find(
                        |action| matches!(action, Action::AssignSpy { city, .. } if *city == post),
                    )
                    })
            {
                if g.apply(pid, action).is_ok() {
                    *g.players[pid]
                        .counters
                        .entry("spaceport_guard_posts".to_string())
                        .or_insert(0) += 1;
                    if let Some(city) = guard_post.and_then(|(_, post)| g.cities.get(&post)) {
                        think!(self.journal(), Military, Decision,
                            "A Spy goes to guard our Spaceport in {}", city.name;
                            "no Spy of ours stands there to stop a Disrupt Rocketry");
                    }
                }
                self.spy_orders_until.insert(
                    spy_id,
                    g.turn + g.standard_duration(SPY_TRAVEL_ORDER_PATIENCE),
                );
                continue;
            }
            // A ready Spy on the fastest launched rival can still disrupt
            // its next accelerator. Use the exact offered mission before a
            // routine posting sends the agent to a slower rival's new pad.
            if let Some(action) = self.native_active_laser_disruption(g, pid, spy_id, &legal) {
                if g.apply(pid, &action).is_ok() {
                    self.spy_orders_until.insert(
                        spy_id,
                        g.turn + g.standard_duration(SPY_MISSION_ORDER_PATIENCE),
                    );
                    *g.players[pid]
                        .counters
                        .entry("native_active_laser_disrupts".to_owned())
                        .or_insert(0) += 1;
                    if let Some(city) = current_city.and_then(|cid| g.cities.get(&cid)) {
                        let racer = &g.players[city.owner].civ;
                        let city_name = &city.name;
                        think!(self.journal(), Military, Decision,
                            "A Spy stays to disrupt {racer}'s Spaceport in {city_name}";
                            "The native host offers Disrupt Rocketry, and the leading launched expedition still has time to build accelerators");
                    }
                    continue;
                }
            }
            let search_stages = self.first_prelaunch_search_stages(
                g,
                spy_id,
                racer_spy_leader,
                &racer_cover,
                &legal,
            );
            let can_divert_to = |g: &Game, cid| {
                search_stages == 0
                    || Self::science_denial_stages(g, g.cities[&cid].owner) >= search_stages
            };
            // `seen-pad-starts-the-denial`: a Spy outside every racer's seen
            // pad cities goes to the best-ranked racer's free one, ahead of
            // every other post. Never taken with the gene off.
            if let Some((pad_city, racer)) = Self::seen_pad_post(
                g,
                pid,
                spy_id,
                current_city,
                &seen_pad_racers,
                &legal,
                search_stages,
                &racer_cover,
            ) {
                if let Some(action) = legal.iter().find(
                    |action| matches!(action, Action::AssignSpy { city, .. } if *city == pad_city),
                ) {
                    if g.apply(pid, action).is_ok() {
                        *g.players[pid]
                            .counters
                            .entry("seen_pad_posts".to_string())
                            .or_insert(0) += 1;
                        self.seen_pad_note(g, pad_city, racer, false);
                    }
                    self.spy_orders_until.insert(
                        spy_id,
                        g.turn + g.standard_duration(SPY_TRAVEL_ORDER_PATIENCE),
                    );
                    continue;
                }
            }
            // `science-denial-spy-reads-the-leader`: an idle spy standing in a
            // foreign city that is no science threat's leaves for the leading
            // threat's free launch city. Never taken when the gene is off,
            // since `denial_leader` is `None` then.
            if denial_leader.is_some_and(|cid| can_divert_to(g, cid))
                && Self::science_denial_spy_reposts_to_the_leader(
                    g,
                    pid,
                    spy_id,
                    current_city,
                    denial_leader,
                    &denial_seats,
                )
            {
                if let Some(action) = legal.iter().find(|action| {
                    matches!(action, Action::AssignSpy { city, .. } if Some(*city) == denial_leader)
                }) {
                    if g.apply(pid, action).is_ok() {
                        *g.players[pid]
                            .counters
                            .entry("denial_spy_posts".to_string())
                            .or_insert(0) += 1;
                    }
                    self.spy_orders_until.insert(
                        spy_id,
                        g.turn + g.standard_duration(SPY_TRAVEL_ORDER_PATIENCE),
                    );
                    continue;
                }
            }
            // `science-denial-every-pad`: an idle spy in a foreign city that
            // is no free pad city of a decisive science threat leaves for the
            // nearest one. Never taken with the gene off (`every_pads` empty).
            // `racer-keeps-the-spies`: …but not out of the leading racer's
            // city, where that gene posted it. Never held with it off.
            // `denial-spies-cover-every-racer`: …nor out of any co-leader's
            // city; the post below moves it to the co-leader it covers.
            let in_racer_leaders_city = racer_spy_leader.is_some_and(|leader| {
                current_city
                    .and_then(|city| g.cities.get(&city))
                    .is_some_and(|city| city.owner == leader || racer_cover.contains(&city.owner))
            });
            if let Some(pad_city) =
                Self::every_pad_repost(g, pid, spy_id, current_city, &every_pads)
                    .filter(|cid| !in_racer_leaders_city && can_divert_to(g, *cid))
            {
                if let Some(action) = legal.iter().find(
                    |action| matches!(action, Action::AssignSpy { city, .. } if *city == pad_city),
                ) {
                    if g.apply(pid, action).is_ok() {
                        *g.players[pid]
                            .counters
                            .entry("every_pad_posts".to_string())
                            .or_insert(0) += 1;
                    }
                    self.spy_orders_until.insert(
                        spy_id,
                        g.turn + g.standard_duration(SPY_TRAVEL_ORDER_PATIENCE),
                    );
                    continue;
                }
            }
            // A spare spy supplies the wing's sight after the home defender,
            // exact science-pad postings have their turn.
            // The helper also preserves coverage of the leading racer.
            if let Some(action) =
                self.wing_capital_spy_action(g, pid, spy_id, plan, &legal, racer_spy_leader)
            {
                let wing_capital_spotting::WingSpyOrder::Act(action) = action else {
                    continue;
                };
                if g.apply(pid, &action).is_ok() {
                    let travel = matches!(action, Action::AssignSpy { .. });
                    let patience = if travel {
                        SPY_TRAVEL_ORDER_PATIENCE
                    } else {
                        SPY_MISSION_ORDER_PATIENCE
                    };
                    self.spy_orders_until
                        .insert(spy_id, g.turn + g.standard_duration(patience));
                    think!(self.journal(), Military, Decision,
                        "A Spy keeps sight for the Bomber wing";
                        "wing-capital-spotting: an idle spare {} while the wing reaches the active rival's capital",
                        if travel { "posts to the capital" } else { "runs a safe mission at the capital" });
                    continue;
                }
            }
            // `racer-keeps-the-spies`: an idle Spy outside the leading space
            // racer's cities (and any culture racer's, and any other racer's
            // where this seat can run the Disrupt Rocketry offered there)
            // goes to the leader, before any pad of it is seen. Never taken
            // with the gene off (`racer_spy_leader` is `None`).
            let racer_spy_searching = self.racer_spy_search().is_some_and(|search| {
                Self::racer_spy_searching(g, spy_id, current_city, racer_spy_leader, search, &legal)
            });
            // The racer this Spy leaves while the host still offers Disrupt
            // Rocketry where it stands: an offer the board cannot run (its pad
            // there reads pillaged from a fogged sighting) no longer holds it.
            let racer_spy_left_offer = current_city
                .and_then(|city| g.cities.get(&city))
                .filter(|city| {
                    racer_spy_racers.contains(&city.owner)
                        && Some(city.owner) != racer_spy_leader
                        && Self::racer_spy_disrupt_offered(g, spy_id, &legal)
                })
                .map(|city| (g.players[city.owner].civ.to_string(), city.name.clone()));
            // `spies-mass-on-the-leading-racer`: a Spy in another racer's
            // city leaves for a free pad city of the leader once the leader
            // has landed a project. Never taken with the gene off.
            if let Some(post) = self.spy_masses_on_the_leader(
                g,
                spy_id,
                current_city,
                race_leader,
                &racer_spy_racers,
                &legal,
            ) {
                if let Some(action) = legal.iter().find(
                    |action| matches!(action, Action::AssignSpy { city, .. } if *city == post),
                ) {
                    if g.apply(pid, action).is_ok() {
                        *g.players[pid]
                            .counters
                            .entry("leader_mass_posts".to_string())
                            .or_insert(0) += 1;
                        let to = g.cities[&post].name.clone();
                        let leader = g.players[g.cities[&post].owner].civ.to_string();
                        let from = current_city
                            .and_then(|city| g.cities.get(&city))
                            .map_or_else(String::new, |city| city.name.clone());
                        think!(self.journal(), Military, Decision,
                               "A Spy leaves {from} for {leader}'s Spaceport in {to}";
                               "spies-mass-on-the-leading-racer: {leader} leads the space \
                                race and has landed a project; its free pad outranks \
                                another racer's");
                    }
                    self.spy_orders_until.insert(
                        spy_id,
                        g.turn + g.standard_duration(SPY_TRAVEL_ORDER_PATIENCE),
                    );
                    continue;
                }
            }
            if let Some(post) = Self::racer_spy_post(
                g,
                spy_id,
                current_city,
                racer_spy_leader,
                &racer_spy_racers,
                &legal,
                self.racer_spy_search(),
                &every_pad_threats,
            ) {
                if let Some(action) = legal.iter().find(
                    |action| matches!(action, Action::AssignSpy { city, .. } if *city == post),
                ) {
                    if g.apply(pid, action).is_ok() {
                        *g.players[pid]
                            .counters
                            .entry("racer_spy_posts".to_string())
                            .or_insert(0) += 1;
                        let city_name = g.cities[&post].name.clone();
                        let racer = g.players[g.cities[&post].owner].civ.to_string();
                        if racer_spy_searching {
                            *g.players[pid]
                                .counters
                                .entry("racer_spy_searches".to_string())
                                .or_insert(0) += 1;
                            let here = current_city
                                .and_then(|city| g.cities.get(&city))
                                .map_or_else(String::new, |city| city.name.clone());
                            let landed = racer_spy_leader
                                .map_or(0, |leader| Self::science_denial_stages(g, leader));
                            // `denial-spies-cover-every-racer`: the unseen
                            // cities of the co-leader this Spy covers.
                            let unseen = if racer_cover.is_empty() {
                                self.racer_spy_unseen_cities(g, pid)
                                    .map_or(0, |(_, unseen)| unseen)
                            } else {
                                racer_spy_leader
                                    .map_or(0, |leader| Self::racer_unseen_cities(g, leader))
                            };
                            think!(self.journal(), Military, Decision,
                                   "A Spy searches {racer}'s {city_name} for the Spaceport";
                                   "racer-spies-search-for-the-pad: {racer} has landed \
                                    {landed} space project(s) and Disrupt Rocketry is not \
                                    offered in {here}, so the pad is elsewhere; {unseen} of \
                                    its cities we have not seen");
                        } else if let Some((left, left_city)) = &racer_spy_left_offer {
                            *g.players[pid]
                                .counters
                                .entry("racer_spy_unrunnable_offers_left".to_string())
                                .or_insert(0) += 1;
                            think!(self.journal(), Military, Decision,
                                   "A Spy leaves {left}'s {left_city} for {racer}'s {city_name}";
                                   "racer-keeps-the-spies: {racer} leads the space race, not \
                                    {left}; the host offers Disrupt Rocketry in {left_city}, but \
                                    every Spaceport of {left} our board holds near it reads \
                                    pillaged, so the Spy cannot run it there");
                        } else if !racer_cover.is_empty() {
                            *g.players[pid]
                                .counters
                                .entry("racer_cover_posts".to_string())
                                .or_insert(0) += 1;
                            let owner = g.cities[&post].owner;
                            let reason = Self::racer_cover_reason(
                                g,
                                spy_id,
                                owner,
                                &racer_spy_racers,
                                &racer_cover,
                            );
                            think!(self.journal(), Military, Decision,
                                   "A Spy goes to {racer}'s {city_name}"; "{reason}");
                        } else {
                            think!(self.journal(), Military, Decision,
                                   "A Spy goes to {racer}'s {city_name}";
                                   "racer-keeps-the-spies: {racer} leads the space race; the Spy \
                                    waits there for Disrupt Rocketry instead of risking its slot \
                                    elsewhere");
                        }
                    }
                    self.spy_orders_until.insert(
                        spy_id,
                        g.turn + g.standard_duration(SPY_TRAVEL_ORDER_PATIENCE),
                    );
                    continue;
                }
            }
            let offensive = current_city
                .and_then(|city| g.cities.get(&city))
                .is_some_and(|city| city.owner != pid);
            if offensive {
                // A seen Spaceport normally triggers disruption before the
                // training step. Both routes must honor the same preparation.
                let prepare = self.spy_prepares_before_mars(g, spy_id, &legal);
                let seen_pad_disrupt =
                    if prepare || self.disrupt_held_for_the_match_point(g, spy_id) {
                        None
                    } else {
                        Self::seen_pad_disrupt(g, pid, spy_id, &seen_pad_racers)
                    };
                if let Some(action) = seen_pad_disrupt {
                    if g.apply(pid, &action).is_ok() {
                        *g.players[pid]
                            .counters
                            .entry("seen_pad_disrupts".to_string())
                            .or_insert(0) += 1;
                        if let Some((cid, racer)) = current_city.and_then(|cid| {
                            Self::seen_pad_racer_at(&seen_pad_racers, Some(cid))
                                .map(|racer| (cid, racer))
                        }) {
                            self.seen_pad_note(g, cid, racer, true);
                        }
                    }
                    self.spy_orders_until.insert(
                        spy_id,
                        g.turn + g.standard_duration(SPY_MISSION_ORDER_PATIENCE),
                    );
                    continue;
                }
                // `disrupt-before-the-sources`: in a racer's city an offered
                // Disrupt Rocketry comes before the training step.
                let training_yields = g.spies[&spy_id].level < 2
                    && !prepare
                    && self.training_yields_to_the_disrupt(
                        g,
                        spy_id,
                        &legal,
                        &racer_spy_racers,
                        &every_pad_threats,
                    );
                if training_yields {
                    self.journal_training_yields(g, spy_id);
                }
                if g.spies[&spy_id].level < 2 && !training_yields {
                    if let Some(action) = legal.iter().find(|action| {
                        matches!(action, Action::SpyMission { mission, .. } if mission == "gain_sources")
                    }) {
                        let _ = g.apply(pid, action);
                        self.spy_orders_until.insert(
                            spy_id,
                            g.turn + g.standard_duration(SPY_MISSION_ORDER_PATIENCE),
                        );
                        continue;
                    }
                }
                // `science-denial-every-pad`: in a decisive science threat's
                // city, Disrupt Rocketry whenever it is offered. `None` with
                // the gene off (`every_pad_threats` empty).
                let every_pad = if self.disrupt_held_for_the_match_point(g, spy_id) {
                    None
                } else {
                    Self::every_pad_disrupt(g, pid, spy_id, &every_pad_threats)
                };
                if let Some(action) = every_pad {
                    if g.apply(pid, &action).is_ok() {
                        *g.players[pid]
                            .counters
                            .entry("every_pad_disrupts".to_string())
                            .or_insert(0) += 1;
                        self.every_pad_note(g, spy_id);
                    }
                    self.spy_orders_until.insert(
                        spy_id,
                        g.turn + g.standard_duration(SPY_MISSION_ORDER_PATIENCE),
                    );
                    continue;
                }
                // `racer-keeps-the-spies`: in a space racer's city, Disrupt
                // Rocketry when offered, else only a safe operation, and the
                // Spy keeps its slot. Never taken with the gene off.
                if Self::racer_spy_city_is_a_racers(g, &racer_spy_racers, current_city) {
                    if let Some(action) = Self::racer_spy_operation(&legal) {
                        let _ = g.apply(pid, action);
                        self.spy_orders_until.insert(
                            spy_id,
                            g.turn + g.standard_duration(SPY_MISSION_ORDER_PATIENCE),
                        );
                    }
                    continue;
                }
                let science_denial_pressure = current_city
                    .and_then(|city| g.cities.get(&city))
                    .is_some_and(|city| {
                        if !self.deny_leaders || plan.strategy != GrandStrategy::Science {
                            return false;
                        }
                        let pressure = self.rival_victory_pressure(g, city.owner);
                        pressure.strategy == GrandStrategy::Science
                            && pressure.progress >= SCIENCE_ROCKETRY_DENIAL_PROGRESS
                    });
                let operation = legal
                    .iter()
                    .filter_map(|action| {
                        let Action::SpyMission {
                            spy,
                            mission,
                            target,
                        } = action
                        else {
                            return None;
                        };
                        if matches!(mission.as_str(), "gain_sources" | "counterspy") {
                            return None;
                        }
                        let city = current_city?;
                        let defender = g.cities[&city].owner;
                        // `racer-keeps-the-spies`: no capture-risk operation
                        // outside every racer's cities while a racer exists.
                        // Never taken with the gene off.
                        if !racer_spy_racers.is_empty()
                            && !racer_spy_racers.contains(&defender)
                            && Self::racer_spy_risky(mission)
                        {
                            return None;
                        }
                        let active = crate::game::SpyMission {
                            kind: mission.clone(),
                            city,
                            target: *target,
                            started: g.turn,
                            ends: g.turn,
                        };
                        let strategic = match (plan.strategy, mission.as_str()) {
                            (GrandStrategy::Science, "steal_tech_boost") => 320.0,
                            (GrandStrategy::Science, "disrupt_rocketry") => {
                                290.0
                                    + if science_denial_pressure {
                                        SCIENCE_ROCKETRY_DENIAL_PRIORITY
                                    } else {
                                        0.0
                                    }
                            }
                            (GrandStrategy::Culture, "great_work_heist") => 340.0,
                            (GrandStrategy::Culture, "siphon_funds") => 135.0,
                            (GrandStrategy::Diplomacy, "fabricate_scandal") => 330.0,
                            (GrandStrategy::Diplomacy, "listening_post") => 185.0,
                            (GrandStrategy::Conquest, "neutralize_governor") => 310.0,
                            (GrandStrategy::Conquest, "sabotage_production") => 260.0,
                            (GrandStrategy::Conquest, "recruit_partisans") => 245.0,
                            (GrandStrategy::Conquest, "foment_unrest") => 230.0,
                            (GrandStrategy::Conquest, "breach_dam") => 210.0,
                            (_, "siphon_funds") => 150.0,
                            (_, "steal_tech_boost") => 145.0,
                            (_, "great_work_heist") => 135.0,
                            (_, "neutralize_governor") => 125.0,
                            (_, "fabricate_scandal") => 120.0,
                            (_, "listening_post") => 75.0,
                            _ => 100.0,
                        } + if plan.target_player == Some(defender) {
                            90.0
                        } else {
                            0.0
                        }
                        // `science-threat-denial`: `disrupt_rocketry` is the
                        // model's launch sabotage — it pillages the pad and
                        // zeroes the city's spaceport-project progress — so
                        // it outranks every other operation in a threat's
                        // city, at our threshold rather than at Mars. Zero
                        // when the gene is off. See
                        // `advanced/science_threat_denial.rs`.
                        + Self::science_denial_spy_mission_bonus(&denial_seats, defender, mission)
                        // Against a Culture threat (>= 50% pressure), stealing
                        // a Great Work cuts their Tourism AND raises our
                        // Culture/Tourism, outranking routine siphon/unrest
                        // while staying below launch sabotage.
                        + if mission == "great_work_heist"
                            && culture_spy_threats.contains(&defender)
                        {
                            220.0
                        } else {
                            0.0
                        };
                        Some((
                            strategic * g.spy_success_chance(*spy, &active),
                            mission,
                            action,
                        ))
                    })
                    .max_by(|left, right| {
                        left.0
                            .partial_cmp(&right.0)
                            .unwrap()
                            .then_with(|| right.1.cmp(left.1))
                    })
                    .map(|(_, _, action)| action);
                if let Some(action) = operation {
                    let _ = g.apply(pid, action);
                    self.spy_orders_until.insert(
                        spy_id,
                        g.turn + g.standard_duration(SPY_MISSION_ORDER_PATIENCE),
                    );
                    continue;
                }
            }
            let assignment = legal
                .iter()
                .filter_map(|action| match action {
                    Action::AssignSpy { city, .. } if g.cities[city].owner != pid => {
                        let target = &g.cities[city];
                        let strategic = if plan.target_player == Some(target.owner) {
                            180
                        } else {
                            0
                        } + match plan.strategy {
                            GrandStrategy::Science => {
                                i32::from(target.districts.contains_key(crate::name!("campus")))
                                    * 90
                                    + i32::from(
                                        target.districts.contains_key(crate::name!("spaceport")),
                                    ) * 150
                            }
                            GrandStrategy::Culture => {
                                i32::from(
                                    target
                                        .districts
                                        .contains_key(crate::name!("theater_square")),
                                ) * 140
                            }
                            GrandStrategy::Diplomacy => {
                                i32::from(g.players[target.owner].is_minor) * 180
                            }
                            GrandStrategy::Conquest => {
                                i32::from(g.city_can_strike(target)) * 35
                                    + i32::from(g.players[target.owner].governors.contains(city))
                                        * 120
                            }
                            _ => {
                                i32::from(
                                    target
                                        .districts
                                        .contains_key(crate::name!("commercial_hub")),
                                ) * 70
                            }
                        };
                        Some((
                            strategic
                                + target.pop * 8
                                + target.districts.len() as i32 * 14
                                + target.wonders.len() as i32 * 24
                                // `science-threat-denial`: the pad that is
                                // actually going to launch is the posting,
                                // for one spy. Zero when the gene is off or
                                // a spy of ours is already bound there. See
                                // `advanced/science_threat_denial.rs`.
                                + Self::science_denial_spy_assignment_bonus(
                                    g,
                                    pid,
                                    spy_id,
                                    &denial_pads,
                                    *city,
                                )
                                // `science-denial-spy-reads-the-leader`: the
                                // leading threat's pad outranks the rest.
                                // Zero when the gene is off.
                                + Self::science_denial_leader_spy_assignment_bonus(
                                    g,
                                    pid,
                                    spy_id,
                                    denial_leader,
                                    *city,
                                )
                                // `science-denial-every-pad`: every free pad
                                // city of a decisive threat. Zero with the
                                // gene off.
                                + Self::every_pad_assignment_bonus(
                                    g,
                                    pid,
                                    spy_id,
                                    &every_pads,
                                    *city,
                                )
                                // Against a Culture threat, post spare spies
                                // to Theater Square cities holding Great Works
                                // we have an open slot to house.
                                + if culture_heist_cities.contains(city) {
                                    160
                                } else {
                                    0
                                },
                            std::cmp::Reverse(*city),
                            action,
                        ))
                    }
                    _ => None,
                })
                .max_by_key(|(score, city, _)| (*score, *city))
                .map(|(_, _, action)| action);
            if let Some(action) = assignment {
                let posted = g.apply(pid, action).is_ok();
                // `science-threat-denial`: the seat's record of a posting to
                // a threat's pad, so a screen row can say the espionage rung
                // reached the board. Never taken when the gene is off, since
                // `denial_pads` is empty then.
                if posted
                    && matches!(action, Action::AssignSpy { city, .. } if denial_pads.contains(city))
                {
                    *g.players[pid]
                        .counters
                        .entry("denial_spy_posts".to_string())
                        .or_insert(0) += 1;
                }
                self.spy_orders_until.insert(
                    spy_id,
                    g.turn + g.standard_duration(SPY_TRAVEL_ORDER_PATIENCE),
                );
            }
        }
        self.note_spy_order_turns(g, &patience_before);
    }

    /// `(request_gold, request_gpt)` reparations requested when offering peace
    /// to `other` from clear military superiority. Returns `(0.0, 0.0)` when
    /// routed, exiting an unchosen war or home-front truce, on odd turns (so a
    /// declined reparations offer falls back cleanly to white peace on the very
    /// next turn), or when we do not hold at least `1.25x` military power.
    ///
    /// Modern controllers (`battlefront_observation`) complement lump Gold with
    /// affordable 30-turn `request_gpt` (`DiplomacyDealView.lua:84,940-944`) up
    /// to the 240 Gold equivalent cap so beaten low-treasury rivals pay
    /// recurring reparations instead of leaving cash on the table. Frozen
    /// `legacy()` retains its lump-only `>= 25` Gold ask and never asks GPT.
    pub(crate) fn peace_reparations_ask(
        &self,
        g: &Game,
        pid: usize,
        other: usize,
        unchosen: bool,
        home_truce: bool,
    ) -> (f64, f64) {
        if self.peace_routed.contains(&other) || unchosen || home_truce || !g.turn.is_multiple_of(2)
        {
            return (0.0, 0.0);
        }
        let my_power = g.military_power(pid);
        let their_power = g.military_power(other);
        if my_power < their_power * 1.25 {
            return (0.0, 0.0);
        }
        let their_gold = g.players[other].gold.max(0.0);
        let raw_lump = (their_gold * 0.60).min(240.0).floor();
        if !self.battlefront_observation {
            return if raw_lump >= 25.0 {
                (raw_lump, 0.0)
            } else {
                (0.0, 0.0)
            };
        }
        let deal_turns = g.diplomatic_deal_turns().max(1) as f64;
        let avail_gpt = g.available_deal_gpt(other).floor().max(0.0);
        // Prefer lump Gold when the rival holds a healthy treasury (immediate
        // and cancellation-proof). When cash alone falls below the 180 Gold
        // grievance-safe ceiling, top up with conservative affordable 30-turn
        // GPT (up to 35% of available GPT) so beaten low-treasury rivals
        // actually accept recurring reparations instead of refusing peace.
        let gpt_cap = 180.0;
        let desired_gpt = if avail_gpt >= 1.0 {
            (avail_gpt * 0.35).floor().max(1.0).min(avail_gpt)
        } else {
            0.0
        };
        if raw_lump >= gpt_cap {
            return (raw_lump, 0.0);
        }
        let lump = if raw_lump >= 25.0 {
            raw_lump
        } else if desired_gpt >= 1.0 {
            let max_gpt_by_cap = (gpt_cap / deal_turns).floor();
            let reserved_cash = desired_gpt.min(max_gpt_by_cap).min(their_gold.floor());
            raw_lump.min((their_gold - reserved_cash).floor().max(0.0))
        } else {
            0.0
        };
        let remaining_cap = (gpt_cap - lump).max(0.0);
        let max_gpt_by_cap = (remaining_cap / deal_turns).floor();
        let max_gpt_by_cash = (their_gold - lump).floor().max(0.0);
        let gpt = desired_gpt
            .min(max_gpt_by_cap)
            .min(max_gpt_by_cash)
            .max(0.0);
        let total = lump + gpt * deal_turns;
        if total >= 25.0 {
            (lump, gpt)
        } else {
            (0.0, 0.0)
        }
    }

    /// `(give_gold, give_gpt)` tribute attached to a routed peace retry in
    /// simulation, matching the live bridge's bounded tribute contract
    /// (`CivvisTrade.peaceAffordable`, `25%` lump cap, `300` total Gold equiv
    /// over `diplomatic_deal_turns()`, keeping net GPT non-negative). Even
    /// turns offer white peace first so a willing rival ends the war for free;
    /// odd turns attach tribute when routed. When lump treasury alone falls
    /// below `denied_peace_tribute_price`, modern controllers combine lump
    /// Gold with affordable whole-number GPT (`1-3` GPT on low-treasury
    /// `17-60` Gold seats); frozen `legacy()` retains its `25` lump-only
    /// floor and never offers GPT.
    pub(crate) fn peace_tribute_offer(&self, g: &Game, pid: usize, other: usize) -> (f64, f64) {
        if !self.peace_routed.contains(&other) || g.turn.is_multiple_of(2) {
            return (0.0, 0.0);
        }
        let lump = (g.players[pid].gold * 0.25).floor().clamp(0.0, 300.0);
        if !self.battlefront_observation {
            return if lump >= 25.0 {
                (lump, 0.0)
            } else {
                (0.0, 0.0)
            };
        }
        let target = Self::denied_peace_tribute_price(g);
        if lump >= target && lump >= 10.0 {
            return (lump, 0.0);
        }
        let deal_turns = g.diplomatic_deal_turns().max(1) as f64;
        let avail_gpt = g.available_deal_gpt(pid).floor().max(0.0);
        let max_gpt_by_budget = ((300.0 - lump).max(0.0) / deal_turns).floor();
        let max_gpt_by_cash = (g.players[pid].gold - lump).floor().max(0.0);
        let max_gpt = avail_gpt.min(max_gpt_by_budget).min(max_gpt_by_cash);
        if max_gpt >= 1.0 {
            let shortfall = (target - lump).max(0.0);
            let gpt = (shortfall / deal_turns).ceil().clamp(1.0, max_gpt);
            let needed_lump = (target - gpt * deal_turns).max(0.0).ceil();
            let final_lump = lump.min(needed_lump);
            return (final_lump, gpt);
        }
        if lump >= 10.0 {
            (lump, 0.0)
        } else {
            (0.0, 0.0)
        }
    }
}
