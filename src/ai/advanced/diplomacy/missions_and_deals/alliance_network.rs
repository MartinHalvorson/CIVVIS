//! Upgrade existing Declared Friends into distinct secondary Alliances once
//! the seat's primary lane alliance is already standing.
//!
//! `propose_strategic_alliance` returns immediately once the single alliance
//! kind matching `plan.strategy` (or `research-alliance-first`) is active,
//! leaving every other Declared Friend un-allied for the rest of the game.
//! In Civ VI, a civilization can hold all five distinct alliance kinds
//! simultaneously (Research, Economic, Cultural, Military, Religious). Turning
//! an existing Declared Friend into a secondary alliance carries zero new
//! war-lock downside — we are already barred from attacking a Declared Friend
//! — while stacking +1/+2/+3 Diplomatic Favor per turn, trade-route yields,
//! Cultural loyalty immunity, Military shared-enemy combat strength, and a
//! fresh 30-turn non-aggression shield.
//!
//! Guarded on `self.plays_planning_rules()` and an active victory target so
//! `AdvancedAi::legacy()`, frozen rival chairs, and untargeted unit fixtures
//! remain bit-identical. Proposes at most one alliance per turn and only when
//! no other alliance desk (`coalition_alliance_step`,
//! `military_alliance_shield_step`, `propose_strategic_alliance`) proposed one
//! on this turn, keeping the live host's single-session-per-batch invariant.

use crate::ai::advanced::research_alliance::ResearchAllianceLane;
use crate::ai::advanced::{AdvancedAi, GrandStrategy, StrategicPlan};
use crate::game::{Action, Game};
use crate::think;

const SECONDARY_ALLIANCE_CADENCE: u32 = 6;

impl AdvancedAi {
    fn secondary_alliance_order(objective: GrandStrategy) -> [&'static str; 5] {
        match objective {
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

    /// Upgrade one existing Declared Friend into the highest-priority open
    /// secondary alliance kind once our primary lane alliance is already held.
    pub(super) fn propose_secondary_friend_alliance(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        denied_partner: Option<usize>,
    ) {
        if !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || self.conquest_bars_pacts(g, pid)
            || !g.players[pid]
                .civics
                .contains(&crate::name!("civil_service"))
        {
            return;
        }
        let Some(target) = self.active_victory_target(g) else {
            return;
        };
        let nobel_peace_pays = self.nobel_peace_favor_score_value(g, pid, 1.0, 1.0) > f64::EPSILON;
        if !nobel_peace_pays
            && g.turn % SECONDARY_ALLIANCE_CADENCE != pid as u32 % SECONDARY_ALLIANCE_CADENCE
        {
            return;
        }
        let research_first = self.research_alliance_lane(g, pid) == ResearchAllianceLane::Research;
        let primary_kind = if research_first {
            "research"
        } else {
            match plan.strategy {
                GrandStrategy::Science => "research",
                GrandStrategy::Culture => "cultural",
                GrandStrategy::Religion => "religious",
                GrandStrategy::Conquest | GrandStrategy::Recovery => "military",
                GrandStrategy::Expansion | GrandStrategy::Diplomacy => "economic",
            }
        };
        let held_kinds: std::collections::BTreeSet<String> = g.players[pid]
            .alliances
            .values()
            .filter(|alliance| alliance.ends > g.turn)
            .map(|alliance| alliance.kind.clone())
            .collect();
        // Never compete with or delay the primary lane alliance.
        if !held_kinds.contains(primary_kind) {
            return;
        }

        let science_threats = self.science_threat_seats(g, pid);
        let objective = target.strategy();
        for kind in Self::secondary_alliance_order(objective) {
            if held_kinds.contains(kind) {
                continue;
            }
            let partner = {
                let pending_with = |partner: usize| {
                    g.pending_deals.iter().any(|deal| {
                        deal.expires >= g.turn
                            && ((deal.from == pid && deal.to == partner)
                                || (deal.from == partner && deal.to == pid))
                    })
                };
                g.players
                    .iter()
                    .filter(|other| {
                        other.id != pid
                            && other.alive
                            && !other.is_minor
                            && !other.is_barbarian
                            && g.has_met(pid, other.id)
                            && Some(other.id) != denied_partner
                            && plan.target_player != Some(other.id)
                            && !g.is_at_war(pid, other.id)
                            // Only upgrade an existing Declared Friend: zero new
                            // war-lock downside, pure Favor/trade/loyalty/shield upside.
                            && g.are_friends(pid, other.id)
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
                            let connected = if g.routes.iter().any(|route| {
                                route.ends > g.turn
                                    && ((route.owner == pid
                                        && g.cities
                                            .get(&route.dest)
                                            .is_some_and(|destination| destination.owner == other))
                                        || (route.owner == other
                                            && g.cities.get(&route.dest).is_some_and(
                                                |destination| destination.owner == pid,
                                            )))
                            }) {
                                70.0
                            } else {
                                0.0
                            };
                            let science = self.research_alliance_science_term(g, pid, other, kind);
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
                            connected + complement + science + near
                                - g.players[pid]
                                    .grievances
                                    .get(&other)
                                    .copied()
                                    .unwrap_or(0.0)
                        };
                        score(left.id)
                            .partial_cmp(&score(right.id))
                            .unwrap_or(std::cmp::Ordering::Equal)
                            .then_with(|| right.id.cmp(&left.id))
                    })
                    .map(|other| other.id)
            };

            let Some(partner) = partner else {
                continue;
            };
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
                    "Proposing a secondary {} Alliance to Declared Friend {}",
                    kind,
                    g.players[partner].civ;
                    "primary {} alliance is already active; upgrading an existing friend stacks Favor, trade yields, and peace protection",
                    primary_kind
                );
                return;
            }
        }
    }
}
