//! `alliance-remembers-the-refusal`: a partner asked for an alliance that did
//! not ally is not asked again for [`ALLIANCE_REFUSAL_TURNS`] turns.
//!
//! Every live King Culture seat on 2026-11-01 froze on a turn a rival
//! refused our alliance ask: the rival's counter to the refusal sat "Adding
//! to pending" in DiplomacyManager.csv and was never processed (102116Z t120,
//! 063953Z t186, 091422Z t120, 081602Z t149, 143722Z t153). Accepted asks
//! never froze. Most refusals were the same rival asked again on the desks'
//! ten-turn retry: 081602Z asked its partner six times (t144-t222) and was
//! refused six times, 102116Z four times, 091422Z three. A refusal answered
//! the next turn is answered the same ten turns later; thirty turns is long
//! enough for the partner's standing to change (062425Z's third ask of the
//! same rival, 31 turns after its second, was accepted and ran t204-t223).
//!
//! The live board does not carry the refusal itself, so an ask that is not
//! followed by an alliance is read as one: the cool-down starts at the ask
//! and lifts once the partner is allied with us. Both desks that ask
//! (`propose_strategic_alliance` and the coalition) read and write it.
//!
//! ★★ A FRIENDSHIP STEP IS NOT A REFUSAL (2026-11-04). The host takes an
//! alliance in two asks: to a rival that is only Friendly the agent's
//! `CivvisAllianceStep` declares the friendship and asks nothing else, and
//! the alliance itself waits for the next ask, once the friendship stands
//! (`DIPLO_STATE_DECLARED_FRIEND`; "This relationship state is required to
//! make an Alliance", Expansion1_Civilopedia_Text.xml
//! LOC_PEDIA_CONCEPTS_PAGE_DIPLO_12_CHAPTER_CONTENT_PARA_2). The cool-down
//! read that first ask as a refusal and held the partner thirty turns —
//! longer than the friendship it had just won. Live Deity Korea Science
//! civvis-20261104T213449Z (Online speed): the ask to player 3 at t107 was
//! the friendship step (declared), the bar held it to t137, the 21-turn
//! Online friendship had lapsed by then, and the t137 ask was the friendship
//! step again; the alliance itself was never asked, and player 3 won at
//! t173. So the ask remembers whether the partner was a declared friend: a
//! partner that was not, and is one now, took the friendship and is asked
//! for the alliance after [`ALLIANCE_FRIENDSHIP_STEP_TURNS`]. A partner
//! asked while already a friend, or still not one, keeps the full bar. A
//! native board bundles the friendship into the alliance deal, so there an
//! accepted ask is an alliance (no bar) and a refused one leaves no
//! friendship (full bar), exactly as before.
//!
//! ★ AN ACCEPTED ASK IS NOT A REFUSAL ONCE THE ALLIANCE ENDS (2026-12-26). The
//! bar lifted while the partner was allied and came back when the twenty-turn
//! Online alliance lapsed, for the rest of the thirty turns. Filmed Game 11
//! (rhai5-ffa-20261226T121245Z): Vietnam said yes on t90, the alliance ended on
//! t111, and it was not asked again until t120. So the asks of a standing ally
//! are forgotten ([`AdvancedAi::alliance_asks_answered`]).
//!
//! ★ NOR IS AN ASK THE BRIDGE HELD BACK. The live orders binary sends the lane's
//! own alliances only for some lanes ([`AdvancedAi::lane_alliances_cross`]); on
//! the others the ask was dropped and still remembered, which also barred the
//! Military shield. In the same game the Religion seat's ask of t100 never left,
//! and its shield could not ask Vietnam, a friend since t97, until t132.
//!
//! ★ A COLD RIVAL IS NOT ASKED. The host befriends only a rival it reads as
//! Friendly, so the agent refuses an ask of a colder one
//! (`alliance_friendship_not_friendly`), and the batch holds its deals back beside
//! it. In 21 filmed seats, half of the asks went to such a rival.

use super::{AdvancedAi, GrandStrategy, VictoryTarget};
use crate::game::Game;

/// Turns a partner that did not ally is left unasked.
pub(super) const ALLIANCE_REFUSAL_TURNS: u32 = 30;

/// Turns after a friendship step before the alliance itself is asked: the
/// agent's own retry floor for an alliance ask to one rival
/// (`AllianceRetryTurns`, default 5, in `CivvisAllianceStep`). An ask inside
/// it is refused by the agent as `alliance_cooldown` without reaching the
/// rival, yet would be remembered here as a friend's refusal.
pub(super) const ALLIANCE_FRIENDSHIP_STEP_TURNS: u32 = 5;

impl AdvancedAi {
    fn alliance_refusal_active(&self, g: &Game) -> bool {
        self.alliance_remembers_the_refusal || self.large_no_barbarians_planning_game(g)
    }

    /// `alliance-remembers-the-refusal`: whether `partner` was asked within
    /// [`ALLIANCE_REFUSAL_TURNS`] and is not allied with us, or is colder than the
    /// host lets us ask. Never off (auto-armed on large No-Barbarians planning
    /// boards so multi-alliance proposals respect refusal cooldowns).
    /// A partner that was not a declared friend when asked and is one now
    /// took the friendship step: barred only for
    /// [`ALLIANCE_FRIENDSHIP_STEP_TURNS`].
    pub(super) fn alliance_refusal_barred(&self, g: &Game, pid: usize, partner: usize) -> bool {
        if !self.alliance_refusal_active(g) || g.alliance_with(pid, partner).is_some() {
            return false;
        }
        // Absent on a native board, where any rival answers the ask itself.
        if g.players[partner]
            .observed_diplomatic_state
            .get(&pid)
            .is_some_and(|state| !matches!(state.as_str(), "FRIENDLY" | "DECLARED_FRIEND"))
        {
            return true;
        }
        let Some(&(asked, friend_when_asked)) = self.alliance_ask_turns.get(&partner) else {
            return false;
        };
        let bar = if !friend_when_asked && g.are_friends(pid, partner) {
            ALLIANCE_FRIENDSHIP_STEP_TURNS
        } else if self.an_ally_would_shield_us(g, pid, partner) {
            super::friends_become_allies::SHIELD_RETRY
        } else {
            ALLIANCE_REFUSAL_TURNS
        };
        g.turn < asked.saturating_add(bar)
    }

    /// Forget what was asked of every partner that is an ally now: it said yes, and
    /// is asked again once the alliance ends. Nothing is remembered off the genes.
    pub(super) fn alliance_asks_answered(&mut self, g: &Game, pid: usize) {
        self.alliance_ask_turns
            .retain(|partner, _| g.alliance_with(pid, *partner).is_none());
        self.military_alliance_shield_asks
            .retain(|(partner, _), _| g.alliance_with(pid, *partner).is_none());
    }

    /// Whether the live orders binary sends the alliances this seat's lane asks for.
    /// An alliance forbids a war on the ally, which the Domination campaign does not
    /// price. The Culture and Science lanes send theirs under their seat genes, and
    /// a seat with no victory assigned asks as it does on a native board.
    /// On large No-Barbarians planning boards, all peaceful lanes (and non-Conquest
    /// Domination seats in Recovery or answering Science) send their alliances so
    /// disabling 6p-tuned `science-seat-allies` never drops every alliance on 10p FFA.
    pub fn lane_alliances_cross(&self, g: &Game) -> bool {
        if self.large_no_barbarians_planning_game(g) {
            let peaceful_domination = self.active_victory_target(g)
                == Some(VictoryTarget::Domination)
                && (self.science_drive.is_some_and(|drive| drive.answering)
                    || self
                        .plan
                        .as_ref()
                        .is_some_and(|plan| plan.strategy == GrandStrategy::Recovery));
            if matches!(
                self.active_victory_target(g),
                None | Some(
                    VictoryTarget::Diplomacy
                        | VictoryTarget::Science
                        | VictoryTarget::Culture
                        | VictoryTarget::Religion
                )
            ) || peaceful_domination
            {
                return true;
            }
        }
        match self.active_victory_target(g) {
            None | Some(VictoryTarget::Diplomacy) => true,
            Some(VictoryTarget::Culture) => self.culture_seat_allies,
            Some(VictoryTarget::Science) => self.science_seat_allies,
            Some(VictoryTarget::Religion | VictoryTarget::Domination | VictoryTarget::Score) => {
                false
            }
        }
    }

    /// The live orders binary holds back the alliances of a lane that does not send
    /// them ([`Self::lane_alliances_cross`]), so the desks do not ask for them.
    pub fn hold_lane_alliances(&mut self, held: bool) {
        self.alliances_held_by_lane = held;
    }

    /// Whether an alliance this seat's lane asks for reaches its partner.
    pub(super) fn lane_alliances_reach(&self, g: &Game) -> bool {
        !self.alliances_held_by_lane || self.lane_alliances_cross(g)
    }

    /// `alliance-remembers-the-refusal`: an alliance was just asked of
    /// `partner`, a declared friend of ours or not. A no-op off.
    pub(super) fn alliance_note_asked(&mut self, g: &Game, pid: usize, partner: usize) {
        if self.alliance_refusal_active(g) {
            self.alliance_ask_turns
                .insert(partner, (g.turn, g.are_friends(pid, partner)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::opt_in_off_in_both_controllers;
    use super::*;
    use crate::game::AllianceState;

    fn game() -> Game {
        Game::new_full(3, 24, 16, 7_923, 300, 0, false)
    }

    /// A partner asked at turn 10 that did not ally is barred through turn
    /// 39 and asked again from 40; an ally is never barred, and nothing is
    /// remembered or barred off the gene.
    #[test]
    fn a_partner_that_did_not_ally_waits_thirty_turns() {
        let mut g = game();
        let mut ai = AdvancedAi::new();
        ai.enable_alliance_remembers_the_refusal();
        g.turn = 10;
        ai.alliance_note_asked(&g, 0, 1);
        assert!(
            ai.alliance_refusal_barred(&g, 0, 1),
            "barred the turn it was asked"
        );
        assert!(
            !ai.alliance_refusal_barred(&g, 0, 2),
            "another partner is not"
        );
        g.turn = 39;
        assert!(ai.alliance_refusal_barred(&g, 0, 1), "still barred at 39");
        g.turn = 40;
        assert!(!ai.alliance_refusal_barred(&g, 0, 1), "asked again from 40");
        // An ally is never barred.
        g.turn = 20;
        let alliance = AllianceState {
            kind: "research".to_string(),
            points: 0.0,
            level: 1,
            ends: 60,
        };
        g.players[0].alliances.insert(1, alliance.clone());
        g.players[1].alliances.insert(0, alliance);
        assert!(
            !ai.alliance_refusal_barred(&g, 0, 1),
            "allied: not a refusal"
        );
        // Off: nothing is remembered, nothing is barred.
        let mut off = AdvancedAi::new();
        off.alliance_note_asked(&g, 0, 2);
        assert!(off.alliance_ask_turns.is_empty());
        assert!(!off.alliance_refusal_barred(&g, 0, 2));
    }

    /// Live civvis-20261104T213449Z: the t107 ask to a Friendly rival only
    /// declared the friendship. Once that friendship stands the alliance is
    /// asked five turns after the step, not thirty; a partner asked while
    /// already a friend, or one that refused the friendship too, keeps the
    /// full bar.
    #[test]
    fn a_friendship_step_waits_five_turns_not_thirty() {
        let mut g = game();
        let mut ai = AdvancedAi::new();
        ai.enable_alliance_remembers_the_refusal();
        g.turn = 107;
        // Asked while not friends: the host can only declare the friendship.
        ai.alliance_note_asked(&g, 0, 1);
        ai.alliance_note_asked(&g, 0, 2);
        // Player 1 took the friendship; player 2 did not.
        g.players[0].friends_until.insert(1, 128);
        g.players[1].friends_until.insert(0, 128);
        assert!(
            ai.alliance_refusal_barred(&g, 0, 1),
            "inside the agent's retry floor"
        );
        g.turn = 111;
        assert!(
            ai.alliance_refusal_barred(&g, 0, 1),
            "still inside it at 111"
        );
        g.turn = 112;
        assert!(
            !ai.alliance_refusal_barred(&g, 0, 1),
            "the new friend is asked for the alliance at 112"
        );
        assert!(
            ai.alliance_refusal_barred(&g, 0, 2),
            "a rival that refused the friendship keeps the thirty-turn bar"
        );
        // Asked again, now as a friend, and not allied: a real refusal.
        ai.alliance_note_asked(&g, 0, 1);
        g.turn = 141;
        assert!(
            ai.alliance_refusal_barred(&g, 0, 1),
            "a friend that refused the alliance waits thirty turns"
        );
        g.turn = 142;
        assert!(!ai.alliance_refusal_barred(&g, 0, 1));
    }

    fn ally(g: &mut Game, partner: usize, ends: u32) {
        let alliance = AllianceState {
            kind: "research".to_string(),
            points: 0.0,
            level: 1,
            ends,
        };
        g.players[0].alliances.insert(partner, alliance.clone());
        g.players[partner].alliances.insert(0, alliance);
    }

    /// Filmed Game 11: Vietnam allied on the t90 ask and the alliance ended on t111.
    /// It is asked again that turn, by either desk; a rival that refused is not.
    #[test]
    fn an_ally_is_asked_again_as_soon_as_the_alliance_ends() {
        let mut g = game();
        let mut ai = AdvancedAi::new();
        ai.enable_alliance_remembers_the_refusal();
        g.turn = 90;
        ai.alliance_note_asked(&g, 0, 1);
        ai.alliance_note_asked(&g, 0, 2);
        for partner in [1, 2] {
            ai.military_alliance_shield_asks
                .insert((partner, "military"), (90, true));
        }
        g.turn = 91;
        ally(&mut g, 1, 111);
        ai.alliance_asks_answered(&g, 0);
        g.turn = 111;
        g.players[0].alliances.clear();
        g.players[1].alliances.clear();
        ai.alliance_asks_answered(&g, 0);
        assert!(!ai.alliance_refusal_barred(&g, 0, 1), "it said yes");
        assert!(ai.alliance_refusal_barred(&g, 0, 2), "it said no");
        assert_eq!(
            ai.military_alliance_shield_asks.keys().collect::<Vec<_>>(),
            [&(2, "military")]
        );
    }

    /// The host lets us befriend, and so ally, only a rival it reads as Friendly.
    #[test]
    fn a_rival_colder_than_friendly_is_not_asked() {
        let mut g = game();
        let mut ai = AdvancedAi::new();
        for (state, cold) in [
            (None, false),
            (Some("UNFRIENDLY"), true),
            (Some("NEUTRAL"), true),
            (Some("FRIENDLY"), false),
            (Some("DECLARED_FRIEND"), false),
        ] {
            let seen = state.map(|state| (0, state.to_string()));
            g.players[1].observed_diplomatic_state = seen.into_iter().collect();
            ai.alliance_remembers_the_refusal = true;
            assert_eq!(ai.alliance_refusal_barred(&g, 0, 1), cold, "{state:?}");
            ai.alliance_remembers_the_refusal = false;
            assert!(!ai.alliance_refusal_barred(&g, 0, 1));
        }
    }

    /// The live bridge sends no alliance for a Religion or a Domination seat, so
    /// there the lane's desks do not ask. A native board has no such bridge.
    #[test]
    fn a_lane_whose_alliances_are_held_back_does_not_ask() {
        let g = game();
        let reach = |target: Option<VictoryTarget>, held: bool, arm: fn(&mut AdvancedAi)| {
            let mut ai = target.map_or_else(AdvancedAi::new, AdvancedAi::targeting);
            arm(&mut ai);
            ai.hold_lane_alliances(held);
            ai.lane_alliances_reach(&g)
        };
        let bare = |ai: &mut AdvancedAi| {
            ai.disable_culture_seat_allies();
            ai.disable_science_seat_allies();
        };
        for target in [
            VictoryTarget::Religion,
            VictoryTarget::Domination,
            VictoryTarget::Culture,
            VictoryTarget::Science,
        ] {
            assert!(!reach(Some(target), true, bare), "{target:?}");
            assert!(reach(Some(target), false, bare), "{target:?} native");
        }
        assert!(reach(None, true, bare));
        assert!(reach(Some(VictoryTarget::Diplomacy), true, bare));
        assert!(reach(Some(VictoryTarget::Culture), true, |ai| ai
            .enable_culture_seat_allies()));
        assert!(reach(Some(VictoryTarget::Science), true, |ai| ai
            .enable_science_seat_allies()));
    }

    #[test]
    fn alliance_remembers_the_refusal_is_opt_in() {
        opt_in_off_in_both_controllers("alliance-remembers-the-refusal", |ai| {
            ai.alliance_remembers_the_refusal
        });
    }

    #[test]
    fn large_nobarb_fills_secondary_peaceful_alliances_and_opens_lane_bridge_with_parity() {
        let mut g = Game::new_full(6, 74, 46, 915_001, 250, 0, false);
        g.barb_pid = None;
        g.turn = 90;
        let civil_service = crate::name!("civil_service");
        for pid in 0..4 {
            g.players[pid].civics.insert(civil_service);
            if pid > 0 {
                g.players[0].met.insert(pid);
                g.players[pid].met.insert(0);
            }
        }
        // Research Alliance already stands with player 1; player 2 is a
        // Declared Friend, player 3 is merely met (not a friend).
        let research = AllianceState {
            kind: "research".to_string(),
            points: 0.0,
            level: 1,
            ends: 120,
        };
        g.players[0].alliances.insert(1, research.clone());
        g.players[1].alliances.insert(0, research);
        g.players[0].friends_until.insert(2, 120);
        g.players[2].friends_until.insert(0, 120);

        let plan = super::super::StrategicPlan {
            strategy: super::super::GrandStrategy::Science,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 8,
            assessed_turn: g.turn,
        };

        let mut sci = AdvancedAi::targeting(VictoryTarget::Science);
        sci.disable_science_seat_allies();
        sci.hold_lane_alliances(true);
        assert!(
            sci.lane_alliances_reach(&g),
            "large No-Barbarians Science seat sends alliances even without 6p science-seat-allies"
        );
        // Off-cadence turn (90 % 12 != 0): still proposes Economic Alliance to
        // Declared Friend 2 once Research Alliance is already held.
        sci.propose_strategic_alliance(&mut g, 0, &plan, None);
        let deal = g
            .pending_deals
            .iter()
            .find(|deal| deal.from == 0 && deal.to == 2)
            .expect("secondary Economic Alliance proposed to Declared Friend");
        assert_eq!(deal.alliance.as_deref(), Some("economic"));
        assert!(
            !g.pending_deals.iter().any(|deal| deal.to == 3),
            "secondary alliances never target un-friended rivals"
        );

        // Once Economic is also held with player 2, a third friend gets Cultural
        // (never Military).
        let econ = AllianceState {
            kind: "economic".to_string(),
            points: 0.0,
            level: 1,
            ends: 120,
        };
        g.pending_deals.clear();
        g.players[0].alliances.insert(2, econ.clone());
        g.players[2].alliances.insert(0, econ);
        g.players[0].friends_until.insert(3, 120);
        g.players[3].friends_until.insert(0, 120);
        let recovery_plan = super::super::StrategicPlan {
            strategy: super::super::GrandStrategy::Recovery,
            ..plan.clone()
        };
        sci.propose_strategic_alliance(&mut g, 0, &recovery_plan, None);
        let deal3 = g
            .pending_deals
            .iter()
            .find(|deal| deal.from == 0 && deal.to == 3)
            .expect("third Declared Friend receives Cultural Alliance even during Recovery");
        assert_eq!(deal3.alliance.as_deref(), Some("cultural"));

        // Exact parity on Barbarian boards, frozen rivals, and active Conquest Domination.
        let mut barb_g = g.clone();
        barb_g.barb_pid = Some(99);
        barb_g.pending_deals.clear();
        barb_g.turn = 96; // on-cadence for pid 0
        let mut barb_sci = AdvancedAi::targeting(VictoryTarget::Science);
        barb_sci.disable_science_seat_allies();
        barb_sci.hold_lane_alliances(true);
        assert!(
            !barb_sci.lane_alliances_reach(&barb_g),
            "Barbarian board keeps legacy science-seat-allies bridge gate"
        );
        barb_sci.propose_strategic_alliance(&mut barb_g, 0, &plan, None);
        assert!(
            barb_g.pending_deals.is_empty(),
            "Barbarian board stops once Research Alliance is already held"
        );

        let mut frozen_g = g.clone();
        frozen_g.pending_deals.clear();
        frozen_g.turn = 96;
        let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
        frozen.disable_science_seat_allies();
        frozen.hold_lane_alliances(true);
        frozen.set_rival_rules_frozen();
        assert!(!frozen.lane_alliances_reach(&frozen_g));
        frozen.propose_strategic_alliance(&mut frozen_g, 0, &plan, None);
        assert!(frozen_g.pending_deals.is_empty());

        let mut dom = AdvancedAi::targeting(VictoryTarget::Domination);
        dom.hold_lane_alliances(true);
        assert!(
            !dom.lane_alliances_reach(&g),
            "active Domination seat still holds back alliances on large No-Barbarians boards"
        );
    }
}
