//! `multi-alliance-network`: allow empires to build a multi-partner alliance
//! network (up to one of each of the five Civ VI alliance types: Research,
//! Economic, Cultural, Military, Religious) instead of stopping after a single
//! strategy-matched alliance type, and propose immediately to un-allied
//! declared Friends without waiting on the 12-turn cadence.
//!
//! **Why (`src/ai/advanced/diplomacy.rs:655-850`).**
//! - In Civ VI, a player can hold up to five simultaneous alliances with
//!   different friendly majors, earning:
//!   - 30-turn non-aggression protection on each border;
//!   - `+1` to `+3` Diplomatic Favor/turn per active alliance for World
//!     Congress;
//!   - `+2..+4` yield per Trade Route PLUS `+4 Food / +4 Production` per
//!     allied route under `Democracy` and `+2/+2` under `Wisselbanken`;
//!   - Shared visibility and Alliance Level 2/3 compounding bonuses.
//! - Yet `propose_strategic_alliance` currently picks ONE single alliance
//!   kind (`research` for Science, `cultural` for Culture, `economic` for
//!   Diplomacy, etc.) and returns early the moment that single kind is
//!   active — so a Science seat with a Research Alliance NEVER forms an
//!   Economic or Cultural Alliance with its other Friends!
//! - Furthermore, outside Nobel Peace and `research-alliance-first`,
//!   `propose_strategic_alliance` waits up to 11 turns (`g.turn % 12 != pid % 12`)
//!   even when a declared Friend is ready to ally right now.
//!
//! **What the gene does.**
//! - Iterates through all 5 alliance kinds in lane-priority order, skipping
//!   any kind already active, and proposes to the best eligible partner
//!   (honoring every existing threat, denial, counter-target, refusal, and
//!   faith-veto guard).
//! - Immediately acts when an eligible un-allied Friend (`g.are_friends`) is
//!   ready; for non-friends keeps the existing 12-turn / Nobel / Research
//!   cadence so strangers are never spammed.
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::*;

impl AdvancedAi {
    /// Lane-ordered priority list of all five Civ VI alliance types.
    pub(super) fn alliance_kind_order(
        strategy: GrandStrategy,
        research_first: bool,
    ) -> [&'static str; 5] {
        if research_first {
            return ["research", "economic", "cultural", "military", "religious"];
        }
        match strategy {
            GrandStrategy::Science => ["research", "economic", "cultural", "military", "religious"],
            GrandStrategy::Culture => ["cultural", "economic", "research", "religious", "military"],
            GrandStrategy::Religion => {
                ["religious", "economic", "cultural", "research", "military"]
            }
            GrandStrategy::Conquest | GrandStrategy::Recovery => {
                ["military", "economic", "research", "cultural", "religious"]
            }
            GrandStrategy::Expansion | GrandStrategy::Diplomacy => {
                ["economic", "research", "cultural", "religious", "military"]
            }
        }
    }

    /// Multi-alliance proposal pass for `multi-alliance-network`.
    pub(super) fn propose_multi_alliance_network(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        denied_partner: Option<usize>,
        nobel_peace_alliance_pays: bool,
    ) {
        if !self.multi_alliance_network
            || !g.players[pid]
                .civics
                .contains(&crate::name!("civil_service"))
        {
            return;
        }
        let research_first = self.research_alliance_lane(g, pid)
            == research_alliance::ResearchAllianceLane::Research;
        let cadence_open =
            nobel_peace_alliance_pays || research_first || g.turn % 12 == pid as u32 % 12;
        let science_threats = self.science_threat_seats(g, pid);
        let pending_with = |partner: usize| {
            g.pending_deals.iter().any(|deal| {
                deal.expires >= g.turn
                    && ((deal.from == pid && deal.to == partner)
                        || (deal.from == partner && deal.to == pid))
            })
        };

        let kinds = Self::alliance_kind_order(plan.strategy, research_first);
        for kind in kinds {
            let already_have_kind = g.players[pid]
                .alliances
                .values()
                .any(|alliance| alliance.ends > g.turn && alliance.kind == kind);
            if already_have_kind {
                continue;
            }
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
                        && (cadence_open || g.are_friends(pid, other.id))
                        && !pending_with(other.id)
                        && !g.alliance_kind_taken(pid, other.id, kind)
                        && g.players[pid]
                            .grievances
                            .get(&other.id)
                            .copied()
                            .unwrap_or(0.0)
                            < 75.0
                        && self.rival_victory_pressure(g, other.id).progress < 82
                        && !self.domination_counter_target(g, pid, other.id)
                        && !self.domination_capital_prey(g, pid, other.id)
                        && self.nearest_finish_culture_clock(g, other.id).is_none()
                        && !self.science_denial_refuses_alliance(&science_threats, other.id)
                        && !self.research_alliance_barred(g, pid, other.id)
                        && !self.culture_seat_ally_barred(g, pid, other.id)
                        && !self.alliance_refusal_barred(g, pid, other.id)
                        && !self.only_opposing_team(g, pid, other.id)
                        && !self.faith_war_v2_bars_pact(g, pid, other.id)
                        && !self.culture_leader_bars_pact(g, pid, other.id)
                })
                .max_by(|left, right| {
                    let score = |other: usize| {
                        let friendship = if g.are_friends(pid, other) {
                            180.0
                        } else {
                            0.0
                        };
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
                            "religious" => {
                                g.players[other].religion.is_some() as usize as f64 * 45.0
                            }
                            _ => 0.0,
                        };
                        let near = self.culture_seat_ally_nearness(g, pid, other);
                        friendship + connected + complement + science + near
                            - g.players[pid]
                                .grievances
                                .get(&other)
                                .copied()
                                .unwrap_or(0.0)
                    };
                    score(left.id)
                        .total_cmp(&score(right.id))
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
                    think!(
                        self.journal(),
                        Diplomacy,
                        Decision,
                        "Proposing a {} Alliance to {}",
                        kind,
                        g.players[partner].civ;
                        "multi-alliance-network: expanding active alliance network"
                    );
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn three_major_alliance_board() -> Game {
        let mut g = Game::new_full(4, 36, 24, 93_401, 250, 0, false);
        g.units.clear();
        g.turn = 85; // Not divisible by 12 so cadence is closed for non-friends.
        g.found_city_for(0, crate::hex::offset_to_axial(8, 8), None);
        g.found_city_for(1, crate::hex::offset_to_axial(18, 8), None);
        g.found_city_for(2, crate::hex::offset_to_axial(28, 8), None);
        g.found_city_for(3, crate::hex::offset_to_axial(18, 18), None);
        for p in 0..4 {
            g.players[p].civics.insert(crate::name!("early_empire"));
            g.players[p].civics.insert(crate::name!("civil_service"));
        }
        for other in [1, 2, 3] {
            g.players[0].met.insert(other);
            g.players[other].met.insert(0);
        }
        // Player 0 already has a Research Alliance with Player 1, and is
        // declared Friends with Player 2 (no alliance yet).
        g.players[0].friends_until.insert(1, 120);
        g.players[1].friends_until.insert(0, 120);
        g.players[0].friends_until.insert(2, 120);
        g.players[2].friends_until.insert(0, 120);
        g.players[0].alliances.insert(
            1,
            crate::game::AllianceState {
                kind: "research".into(),
                level: 1,
                points: 0.0,
                ends: 120,
            },
        );
        g.players[1].alliances.insert(
            0,
            crate::game::AllianceState {
                kind: "research".into(),
                level: 1,
                points: 0.0,
                ends: 120,
            },
        );
        g.board_written();
        g
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().multi_alliance_network);
        assert!(!AdvancedAi::legacy().multi_alliance_network);
        let mut ai = AdvancedAi::new();
        ai.enable_multi_alliance_network();
        assert!(ai.multi_alliance_network);
        ai.disable_multi_alliance_network();
        assert!(!ai.multi_alliance_network);
    }

    #[test]
    fn science_seat_with_research_alliance_proposes_economic_alliance_to_second_friend() {
        let mut off_g = three_major_alliance_board();
        let mut on_g = off_g.clone();
        let plan = StrategicPlan {
            strategy: GrandStrategy::Science,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: 85,
        };

        let mut off = AdvancedAi::targeting(VictoryTarget::Science);
        off.propose_strategic_alliance(&mut off_g, 0, &plan, None);
        assert!(
            off_g.pending_deals.is_empty(),
            "off: stops after Research Alliance is taken"
        );

        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_multi_alliance_network();
        on.propose_strategic_alliance(&mut on_g, 0, &plan, None);
        assert!(
            on_g.pending_deals
                .iter()
                .any(|d| d.from == 0 && d.to == 2 && d.alliance.as_deref() == Some("economic")),
            "on: immediately proposes Economic Alliance to un-allied Friend 2, deals={:?}",
            on_g.pending_deals
        );
    }
}
