//! The deals a rival has offered, and what the AI asks of its friends: trades,
//! alliances, Embassies and Delegations.

use super::*;

impl AdvancedAi {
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
            let worth = self.incoming_deal_value(g, pid, &deal, plan);
            let affordable = g.players[pid].gold >= deal.request_gold + deal.request_gpt
                && (deal.request_gpt <= 0.0
                    || deal.request_gpt <= g.available_deal_gpt(pid) + 1e-9);
            let secondary_front_white_peace = deal.peace
                && deal.request_gold <= 0.0
                && deal.request_gpt <= 0.0
                && self
                    .secondary_war_front_threat(g, pid, deal.from, plan, g.military_power(pid))
                    .is_some();
            // `edge-unit-rushes-from-the-capital`: the rush takes no friendship
            // from the owner of its target and no peace from the rival its war
            // is pressing. See `advanced/edge_unit_takes_the_soft_city.rs`.
            let accept = affordable
                && (worth >= 0.0 || secondary_front_white_peace)
                && !(deal.peace && self.refuses_peace_from(g, pid, deal.from, plan))
                && !self.edge_rush_refuses_deal(g, deal.from, deal.friendship, deal.peace);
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
        if self
            .secondary_war_front_threat(g, pid, rival, plan, g.military_power(pid))
            .is_some()
        {
            return false;
        }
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
    pub(super) fn send_a_mission(&mut self, g: &mut Game, pid: usize, denied: Option<usize>) {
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
                    && grievances(other.id) < 50.0
                    // `delegations-reach-every-rival`: not one that already
                    // hosts our mission or was just asked.
                    && self.mission_partner_open(g, pid, other.id)
            })
            .max_by(|left, right| {
                g.relationship_opinion(pid, left.id)
                    .total_cmp(&g.relationship_opinion(pid, right.id))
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
        let _ = g.apply(pid, &action);
        self.record_mission_ask(g, &action);
    }
}
