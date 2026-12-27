//! `all-lanes-fill-alliance-slots`: once a seat's primary Alliance type is
//! filled (or unavailable on every eligible partner), fill the remaining open
//! Alliance types (`research`, `economic`, `cultural`, `military`, `religious`)
//! with eligible declared friends and friendly rivals — one proposal per turn.
//!
//! **Why.** In Civ VI Gathering Storm, an empire may hold up to five
//! simultaneous Alliances (one of each type). Every Alliance independently
//! generates `+1` Diplomatic Favor/turn at Level 1 (`+2` at Level 2, `+3` at
//! Level 3 — directly feeding World Congress voting alongside `#10777`),
//! prevents war declarations for 30 turns, grants full shared visibility, and
//! adds `+2` to `+4` yields per Trade Route (plus Cultural loyalty immunity,
//! Military `+5` combat strength, and Research tech boosts).
//!
//! On `origin/main`, `propose_strategic_alliance` selects a single primary
//! `kind` and returns early the moment that one slot is occupied
//! (`if alliances.any(|a| a.kind == kind) { return; }`), leaving all four
//! other Alliance slots permanently empty even when declared friends are
//! eligible — as seen in live Series 3 Game 2 where `p2` sat with two
//! declared friends and zero Alliances until Zulu declared war on turn 225.
//!
//! **The rule.** While armed on a planning seat (`self.plays_planning_rules()`)
//! with `civil_service` known and `!conquest_bars_pacts`:
//! 1. Stock `propose_strategic_alliance` still runs first so primary lanes
//!    (including `research-alliance-first`) claim their top partner first and
//!    at most one Alliance is proposed per turn.
//! 2. When stock `propose_strategic_alliance` makes no proposal (because its
//!    primary slot is already filled, off the 12-turn cadence, or no partner
//!    can take the primary kind), iterate through open Alliance types in
//!    lane-optimal priority order and propose the highest-scoring legal
//!    `(kind, partner)` pair honoring every safety/denial filter of
//!    `propose_strategic_alliance`.
//! 3. Off the 12-turn cadence, only already-declared friends (`g.are_friends`)
//!    are upgraded to an Alliance (zero downside to upgrading an existing
//!    friendship). On the 12-turn cadence, non-Conquest seats that already
//!    hold at least one Alliance may also ally genuinely friendly non-target
//!    rivals (`relationship_opinion >= 15.0`).
//!
//! Fog-honest: scores partners using only public diplomacy ribbon and route
//! facts (never peeks at private rival technology lists). Exact no-op when
//! off, on `AdvancedAi::legacy()`, or on frozen rival chairs.

use super::*;

/// Minimum relationship opinion before proposing a secondary Alliance to a
/// rival who is not yet a declared friend on the 12-turn cadence.
const SECONDARY_ALLIANCE_MIN_OPINION: f64 = 15.0;

impl AdvancedAi {
    /// Lane-prioritized order of all five Gathering Storm Alliance types.
    fn alliance_kind_priority(strategy: GrandStrategy) -> [&'static str; 5] {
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
                ["economic", "research", "cultural", "military", "religious"]
            }
        }
    }

    /// See the module. Proposes at most one Alliance in an open Alliance type
    /// when `propose_strategic_alliance` did not already propose one this turn.
    /// Exact no-op when off, on `AdvancedAi::legacy()`, or on frozen rivals.
    pub(super) fn fill_secondary_alliance_slots(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        denied_partner: Option<usize>,
    ) -> bool {
        if !self.all_lanes_fill_alliance_slots
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || self.conquest_bars_pacts(g, pid)
            || !g.players[pid]
                .civics
                .contains(&crate::name!("civil_service"))
        {
            return false;
        }
        let on_cadence = g.turn % 12 == pid as u32 % 12;
        let has_any_alliance = g.players[pid]
            .alliances
            .values()
            .any(|alliance| alliance.ends > g.turn);
        let allow_friendly_stranger =
            on_cadence && has_any_alliance && plan.strategy != GrandStrategy::Conquest;
        // Fast bail off-cadence when no unallied living declared friend exists.
        if !allow_friendly_stranger
            && !g.players.iter().any(|other| {
                other.id != pid
                    && other.alive
                    && other.is_major()
                    && g.are_friends(pid, other.id)
                    && g.alliance_with(pid, other.id).is_none()
            })
        {
            return false;
        }

        let science_threats = self.science_threat_seats(g, pid);
        let pending_with = |partner: usize| {
            g.pending_deals.iter().any(|deal| {
                deal.expires >= g.turn
                    && ((deal.from == pid && deal.to == partner)
                        || (deal.from == partner && deal.to == pid))
            })
        };

        for kind in Self::alliance_kind_priority(plan.strategy) {
            if g.players[pid]
                .alliances
                .values()
                .any(|alliance| alliance.ends > g.turn && alliance.kind == kind)
            {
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
                        && !pending_with(other.id)
                        && !g.alliance_kind_taken(pid, other.id, kind)
                        && (g.are_friends(pid, other.id)
                            || (allow_friendly_stranger
                                && plan.target_player != Some(other.id)
                                && g.relationship_opinion(pid, other.id)
                                    >= SECONDARY_ALLIANCE_MIN_OPINION))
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
                        let connected = if g.routes.iter().any(|route| {
                            route.ends > g.turn
                                && ((route.owner == pid
                                    && g.cities
                                        .get(&route.dest)
                                        .is_some_and(|dest| dest.owner == other))
                                    || (route.owner == other
                                        && g.cities
                                            .get(&route.dest)
                                            .is_some_and(|dest| dest.owner == pid)))
                        }) {
                            70.0
                        } else {
                            0.0
                        };
                        let complement = match kind {
                            "research" => {
                                self.research_alliance_science_term(g, pid, other, kind)
                                    + Self::research_alliance_science(g, other).min(300.0) * 0.15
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
                        friendship + connected + complement + near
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
                think!(self.journal(), Diplomacy, Decision,
                    "Proposing a {} Alliance to {}", plain(kind), g.players[partner].civ;
                    "all-lanes-fill-alliance-slots: fills an open Alliance slot for Diplomatic Favor, trade yields, and 30-turn peace");
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
#[path = "all_lanes_fill_alliance_slots/tests.rs"]
mod tests;
