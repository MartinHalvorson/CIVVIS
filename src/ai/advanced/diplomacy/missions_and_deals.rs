//! The deals a rival has offered, and what the AI asks of its friends: trades,
//! alliances, Embassies and Delegations.

use super::*;

impl AdvancedAi {
    /// Ask the receiving plan about a Civ VI peace proposal. The adapter
    /// can represent mutual peace, optionally with Gold paid to this seat.
    /// Only a later host board can establish that the fighting stopped.
    pub fn welcomes_peace(
        &self,
        g: &Game,
        pid: usize,
        from: usize,
        gold: u32,
        gold_per_turn: u32,
    ) -> bool {
        let Some(plan) = self.plan.as_ref() else {
            return false;
        };
        if pid == from
            || ![pid, from].iter().all(|&p| {
                g.players
                    .get(p)
                    .is_some_and(|player| player.alive && player.is_major())
            })
            || !g.has_met(pid, from)
            || !g.is_at_war(pid, from)
        {
            return false;
        }
        let offer = DiplomaticDeal {
            id: 0,
            from,
            to: pid,
            give_gold: f64::from(gold),
            give_gpt: f64::from(gold_per_turn),
            request_gold: 0.0,
            request_gpt: 0.0,
            open_borders: false,
            friendship: false,
            peace: true,
            alliance: None,
            joint_war_target: None,
            demand: false,
            promise: None,
            trade: None,
            expires: g.turn,
        };
        self.deal_response(g, pid, &offer, plan).1
    }

    /// Use precisely the same price and strategic vetoes at both tables.
    fn deal_response(
        &self,
        g: &Game,
        pid: usize,
        deal: &DiplomaticDeal,
        plan: &StrategicPlan,
    ) -> (f64, bool) {
        let worth = self.incoming_deal_value(g, pid, deal, plan);
        let affordable = g.players[pid].gold >= deal.request_gold
            && (deal.request_gpt <= 0.0 || deal.request_gpt <= g.available_deal_gpt(pid) + 1e-9);
        let no_city_requested = deal
            .trade
            .as_ref()
            .is_none_or(|trade| trade.request.cities.is_empty());
        let acute_recovery_peace = deal.peace
            && self.plays_planning_rules()
            && no_city_requested
            && plan.strategy == GrandStrategy::Recovery
            && (self.active_victory_target(g) != Some(VictoryTarget::Domination)
                || (self.large_no_barbarians_planning_game(g)
                    && plan.target_player != Some(deal.from)))
            && (g.military_power(pid) < g.military_power(deal.from) * 0.65
                || g.player_city_ids(pid)
                    .iter()
                    .map(|cid| g.city_amenity_surplus(&g.cities[cid]))
                    .sum::<i64>()
                    <= -10);
        // `edge-unit-rushes-from-the-capital`: the rush takes no friendship
        // from the owner of its target and no peace from the rival its war
        // is pressing. See `advanced/edge_unit_takes_the_soft_city.rs`.
        let accept = affordable
            && (worth >= 0.0 || (acute_recovery_peace && worth >= -180.0))
            && !(deal.peace && self.refuses_peace_from(g, pid, deal.from, plan))
            && !self.edge_rush_refuses_deal(g, deal.from, deal.friendship, deal.peace);
        (worth, accept)
    }

    /// Accept or refuse every deal a rival has put to us.
    pub(super) fn answer_deals(&mut self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        let offered: Vec<DiplomaticDeal> = g
            .pending_deals
            .iter()
            .filter(|deal| deal.to == pid && deal.expires >= g.turn)
            .cloned()
            .collect();
        for deal in offered {
            // An answer to one deal can settle another.
            if !g.pending_deals.iter().any(|open| open.id == deal.id) {
                continue;
            }
            let (worth, accept) = self.deal_response(g, pid, &deal, plan);
            if deal.peace && !accept {
                if self.faith_war_keeps_the_war(g, pid, deal.from) {
                    self.journal_faith_war_keeps(g, pid, deal.from, true);
                }
                if self.open_city_keeps_the_war(g, pid, deal.from) {
                    self.journal_open_city_keeps_the_war(g, pid, deal.from, true);
                }
                if self.landing_siege_keeps_the_war(g, pid, deal.from) {
                    self.journal_landing_siege(g, pid, deal.from, true);
                }
            }
            if self.journal().wants(crate::reasoning::Level::Decision) {
                let who = g.players.get(deal.from).map_or_else(
                    || format!("player {}", deal.from),
                    |player| player.civ.clone(),
                );
                let kind = if deal.peace { "peace offer" } else { "deal" };
                think!(self.journal(), Diplomacy, Decision,
                       "{} {who}'s {kind}", if accept { "Accepting" } else { "Refusing" };
                       "worth {worth:+.0} to the {} plan", plan.strategy.as_str());
            }
            let answer = if accept {
                Action::AcceptDeal { deal: deal.id }
            } else {
                Action::RejectDeal { deal: deal.id }
            };
            if g.apply(pid, &answer).is_ok() && accept && deal.peace {
                // Remember the stand-down, so that the war is not declared
                // again as soon as the treaty expires.
                self.peace_until = g.turn.saturating_add(30);
                self.major_war_since = None;
                self.note_post_peace_treaty(g, pid, deal.from);
            }
        }
    }

    /// Whether what we are fighting `rival` for is worth more than any peace.
    fn refuses_peace_from(&self, g: &Game, pid: usize, rival: usize, plan: &StrategicPlan) -> bool {
        self.holds_air_front(g, pid, rival, plan)
            || self.faith_war_keeps_the_war(g, pid, rival)
            || self.culture_leader_war_is_kept(g, pid, rival)
            || self.open_city_keeps_the_war(g, pid, rival)
            || self.landing_siege_keeps_the_war(g, pid, rival)
            || self.team_siege_keeps_the_war(g, pid, rival)
    }

    /// Whether the war with `rival` is the front of the Domination wing
    /// (`air-surge-2`) and the wing has not stalled there.
    pub(super) fn holds_air_front(
        &self,
        g: &Game,
        pid: usize,
        rival: usize,
        plan: &StrategicPlan,
    ) -> bool {
        self.air_surge_holds_front(g, pid, rival)
            && self.stalled_surge_front(g, pid, rival, plan).is_none()
    }

    /// Trade with the rivals, denounce a science threat and look for allies.
    /// `denied` is the rival that gets nothing from us.
    pub(super) fn trade_and_ally(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        denied: Option<usize>,
    ) {
        // A peace treaty is a hard block on `start_war`, so while one holds the
        // campaign target cannot be attacked and withholding trade from it buys
        // nothing: it only forfeits the value, and the chance to load the rival
        // up with contracts that the next declaration cancels. An Alliance or a
        // Friendship stays denied: it would make the war itself illegal when
        // the treaty lapses.
        let denied_trade = denied.filter(|rival| g.peace_treaty_until(pid, *rival).is_none());
        // `foreign-site-buys-the-open-border` reads what the trade slot did.
        let log_before_trade = g.log.len();
        self.strategic_bilateral_trade(g, pid, denied_trade, plan.strategy);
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
        self.alliance_asks_answered(g, pid);
        let lane_asks = !site_passage_bought && self.lane_alliances_reach(g);
        if lane_asks {
            self.coalition_alliance_step(g, pid);
        }
        // `military-alliance-shield-2`: a Military Alliance with the empire
        // fighting our enemy or the neighbour at our border. On a turn it
        // asks, the stock ask waits: the live host opens one alliance
        // session a batch (`hold_deals_beside_an_alliance`), and a held ask
        // would still be remembered as a refusal. See
        // `advanced/military_alliance_shield.rs`.
        let shield_asked =
            !site_passage_bought && self.military_alliance_shield_step(g, pid, plan, denied);
        // `research-alliance-first` runs inside `propose_strategic_alliance`:
        // the kind, the cadence, the ranking's science term and the partner
        // bar. See `advanced/research_alliance.rs`.
        if !shield_asked && lane_asks {
            self.propose_strategic_alliance(g, pid, plan, denied);
        }
    }

    /// Send an Embassy or a Delegation to the rival that likes us best, the
    /// Embassy first: it takes the place of an earlier Delegation. The cadence
    /// is the basic controller's.
    pub(in crate::ai::advanced) fn send_a_mission(
        &mut self,
        g: &mut Game,
        pid: usize,
        denied: Option<usize>,
    ) {
        if g.turn % 8 != pid as u32 % 8 && !self.mission_cadence_due(g, pid) {
            return;
        }
        let grievances = |rival: usize| {
            let held = g.players[pid].grievances.get(&rival);
            held.copied().unwrap_or(0.0)
        };
        let host = g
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
                    && Some(other.id) != denied
                    // `friends-host-our-embassy`: an old war stops no mission to a
                    // rival that takes it, and none goes where none lands.
                    && (grievances(other.id) < 50.0 || self.takes_our_mission(g, pid, other.id))
                    && !self.no_mission_lands_at(g, other.id)
                    // `delegations-reach-every-rival`: not one that already
                    // hosts our mission or was just asked.
                    && self.mission_partner_open(g, pid, other.id)
            })
            .max_by(|left, right| {
                let order = |other: usize| self.mission_order(g, pid, other);
                order(left.id)
                    .cmp(&order(right.id))
                    .then(
                        g.relationship_opinion(pid, left.id)
                            .total_cmp(&g.relationship_opinion(pid, right.id)),
                    )
                    .then(right.id.cmp(&left.id))
            })
            .map(|other| other.id);
        let Some(host) = host else {
            return;
        };
        let us = &g.players[pid];
        let mission = g.diplomatic_mission_to(pid, host);
        let action = if us.civics.contains(&crate::name!("diplomatic_service"))
            && us.gold >= 25.0
            && !mission.is_some_and(|mission| mission.kind == "embassy")
        {
            Action::SendEmbassy { player: host }
        } else if us.gold >= 10.0 && mission.is_none() {
            Action::SendDelegation { player: host }
        } else {
            return;
        };
        let sent = g.apply(pid, &action).is_ok();
        if sent || !self.forgets_a_refused_mission(g) {
            self.record_mission_ask(g, &action);
        }
    }
}

#[cfg(test)]
#[test]
fn peace_advice_uses_the_existing_plan_and_does_not_end_the_war() {
    let mut g = Game::new_full(2, 24, 16, 7_853, 250, 0, false);
    for pid in 0..2 {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|u| g.units[u].kind == "settler")
            .unwrap();
        g.found_city_for(pid, g.units[&settler].pos, None);
        g.remove_unit(settler);
    }
    let home = g.cities[&g.player_city_ids(0)[0]].pos;
    let away = g.cities[&g.player_city_ids(1)[0]].pos;
    g.units.clear();
    for _ in 0..5 {
        g.spawn_test_unit("swordsman", 0, home);
    }
    g.spawn_test_unit("warrior", 1, away);
    g.record_contact(0, 1);
    g.world_era = 1;
    g.turn = 50;
    let mut ai = AdvancedAi::new();
    let mut campaign = AdvancedAi::targeting(VictoryTarget::Domination);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(g.player_city_ids(1)[0]),
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
    };
    assert!(!ai.welcomes_peace(&g, 0, 1, 27, 1));
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    assert!(!ai.welcomes_peace(&g, 0, 1, 27, 1));
    ai.plan = Some(plan.clone());
    campaign.plan = Some(plan);
    assert!(!ai.welcomes_peace(&g, 0, 0, 27, 1));
    assert!(!ai.welcomes_peace(&g, 0, usize::MAX, 27, 1));
    assert!(!ai.welcomes_peace(&g, 0, 1, 0, 0));
    assert!(ai.welcomes_peace(&g, 0, 1, 27, 1));
    assert!(!campaign.welcomes_peace(&g, 0, 1, 27, 1));
    assert!(g.is_at_war(0, 1));
    assert!(g.pending_deals.is_empty());
    g.at_war.clear();
    assert!(!ai.welcomes_peace(&g, 0, 1, 27, 1));
}

#[test]
fn acute_recovery_peace_accepts_modest_non_city_tribute_with_frozen_parity() {
    let mut g = Game::new_full(2, 24, 16, 88_211, 250, 0, false);
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
    }
    let cap = g.found_city_for(0, (4, 6), None);
    let away = g.found_city_for(1, (14, 10), None);
    let home_pos = g.cities[&cap].pos;
    let away_pos = g.cities[&away].pos;
    g.units.clear();
    g.spawn_test_unit("warrior", 0, home_pos);
    for _ in 0..8 {
        g.spawn_test_unit("knight", 1, away_pos);
    }
    g.record_contact(0, 1);
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    g.players[0].gold = 600.0;
    g.turn = 120;
    g.board_written();

    let deal = DiplomaticDeal {
        id: 7,
        from: 1,
        to: 0,
        give_gold: 0.0,
        give_gpt: 0.0,
        request_gold: 400.0,
        request_gpt: 0.0,
        open_borders: false,
        friendship: false,
        peace: true,
        alliance: None,
        joint_war_target: None,
        demand: false,
        promise: None,
        trade: None,
        expires: g.turn,
    };
    let plan = StrategicPlan {
        strategy: GrandStrategy::Recovery,
        target_player: Some(1),
        target_city: None,
        threatened_city: Some(cap),
        desired_cities: 6,
        assessed_turn: g.turn,
    };
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    let (worth, accept) = ai.deal_response(&g, 0, &deal, &plan);
    assert!(
        (-180.0..0.0).contains(&worth),
        "fixture: modest negative peace worth ({worth})"
    );
    assert!(
        accept,
        "planning seat in acute outgunned Recovery accepts affordable non-city peace down to -180 worth"
    );

    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    assert!(
        !frozen.deal_response(&g, 0, &deal, &plan).1,
        "frozen rival preserves strict >= 0.0 peace threshold"
    );
}
