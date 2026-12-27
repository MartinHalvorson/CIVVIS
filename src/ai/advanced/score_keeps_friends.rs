//! `score-seat-keeps-friends` (opt-in): every seat but a Domination one
//! accepts every declared friendship a major offers it and offers one to
//! every met major the host lets it, nearest first. The tag keeps the name
//! of the Score seat it was written for.
//!
//! **Every lane but Domination** (operator, 2026-11-13 15:55Z: the Rome lane
//! plays the Science target to turn 250 and "whatever win condition works").
//! The gene acts on a Science, Culture, Diplomatic, Religious or Score
//! target, and on an untargeted seat whose plan is not Conquest
//! ([`AdvancedAi::score_keeps_friends_on`]). A friendship forgoes only the
//! freedom to declare, which a conquest seat needs and no other does. On a
//! Religious target `friendship-spares-the-converter` holds as it always did:
//! the faith we must fight there is the race itself.
//!
//! **Why (live Deity Rome, Score target, 6-player Continents, Online).** A
//! census of 94 live declarations on our seats found none while a declared
//! friendship or alliance stood (0 in about 4,500 rival-turns at peace),
//! against 0.31 per 100 rival-turns when the rival read Unfriendly and 0.71
//! when it had denounced us. The Score seat loses Rome or collapses in about
//! 3 games of 10 after a neighbour declares, each costing 250-400 points.
//! Yet tonight's Rome runs refused 52 friendships the AI offered
//! (`diplomacy_choice` rows `DECLARE_FRIEND`, initiator the rival,
//! `CHOICE_NEGATIVE` then `HUMAN_REFUSE_DEAL`): the control mod answers a
//! leader's statement in `CivvisControlAutoClose.lua` with a NEGATIVE-first
//! ladder, and only the delegation and embassy visits were ever welcomed.
//! The seat's own offers already land (185 accepted the same nights), but
//! `befriend-the-strongest` asks one rival every third turn, the strongest
//! first.
//!
//! **The gene.** On those seats:
//!
//! 1. **Accept.** Every order batch renews a one-turn lease in the dialogue
//!    closer (`LuaEvents.CivvisDialogueKeepsFriends`, carried by a
//!    `combat_policy` order `SCORE_SEAT_KEEPS_FRIENDS`). Under it a major's
//!    `DECLARE_FRIEND` offer is answered with its `CHOICE_POSITIVE`
//!    (`DiplomacyStatements_DeclareFriendship.xml:82-83`,
//!    `LOC_DIPLO_DECLARE_FRIEND_CHOICE_POSITIVE`), except from the rival whose
//!    city `score-seat-takes-what-pays` names as the campaign's
//!    ([`AdvancedAi::score_keeps_friends_spares`]), and a converter whose
//!    faith stands at match point, which keep the refusal.
//!    `friendship-spares-the-converter` otherwise does not hold an offer, a
//!    renewal or an accept on this seat
//!    ([`AdvancedAi::score_friends_spare_the_converter`]): live
//!    `civvis-20261113T083412Z` let India's friendship lapse from t96 on
//!    "their faith is the one we must fight", on a seat that founded no faith
//!    and fights no faith war below match point.
//!    The closer reports `"keeps_friends":"accept"` or `"spared"` on its
//!    `diplomacy_choice` row.
//! 2. **Offer.** `befriend-the-strongest`'s offer runs every turn instead of
//!    every third, with or without that gene, and asks the nearest met major
//!    first (fewest tiles between any two of our cities), then the strongest.
//!    The host still befriends only from Friendly, at peace and with no deal
//!    pending, so a rival is asked as soon as it allows it, a lapsed friend
//!    first (`friendship-keeps-the-peace`'s renewal). Never the campaign's
//!    target and never a rival at war with us.
//!
//! **Past the race** (live, 15 games from 2026-11-13 10:06Z):
//! `friendship-ends-at-the-race` held 356 offers and renewals to a racing
//! rival, while the Score seat's denial wars took no city in 32 tries. On
//! this seat it no longer holds one. The seat also issues no denouncement of
//! its own ([`AdvancedAi::score_friends_hold_the_denouncement`]), except on
//! the rival its own Score campaign names: the declaration desk's opening
//! and the air surge's Arm-phase denouncement (live
//! `civvis-20261113T122419Z` denounced Georgia at t130 appointing an air
//! surge, and lost its friendship).
//!
//! No AI-offered alliance appeared in the same logs (the only alliance rows
//! are our own proposals), so nothing here answers one. The seat's denounces
//! on those nights all came from `launcher-war-serves-every-lane` before its
//! counter to a rival's space launch, which this gene leaves alone.
//!
//! Off, or for a Domination target (or an untargeted Conquest plan), nothing
//! changes. Grep the journal for `score-seat-keeps-friends:`.

use super::*;

impl AdvancedAi {
    /// The gene is on and the seat does not play for conquest: any active
    /// victory target but Domination, or no target and a plan that is not
    /// Conquest.
    pub(super) fn score_keeps_friends_on(&self, g: &Game) -> bool {
        self.score_seat_keeps_friends
            && match self.active_victory_target(g) {
                Some(VictoryTarget::Domination) => self.domination_flank_friends_active(g),
                Some(_) => true,
                None => self
                    .plan
                    .as_ref()
                    .is_none_or(|plan| plan.strategy != GrandStrategy::Conquest),
            }
    }

    /// The rival whose city `score-seat-takes-what-pays` names as the
    /// campaign's, which is neither befriended nor accepted. `None` when no
    /// city is named, with that gene off and off the Score lane.
    pub(crate) fn score_keeps_friends_spares(&self, g: &Game) -> Option<usize> {
        if !self.score_take_names_a_city(g) {
            return None;
        }
        // The city is named by its tile (the live mirror renumbers cities
        // and players' ids hold): its owner this frame is the rival spared.
        let (pos, _, _) = self.score_take_state.named.as_ref()?;
        let cid = g.city_at(*pos)?;
        Some(g.cities[&cid].owner)
    }

    /// Whether `rival`'s faith stands at match point against us: the reading
    /// `faith-war-at-match-point` and `score-seat-holds-its-faith-strikes`
    /// use (every other living major follows it, or the religion lane reads
    /// its match point).
    pub(super) fn score_friend_faith_at_match_point(
        &self,
        g: &Game,
        pid: usize,
        rival: usize,
    ) -> bool {
        Self::we_are_the_last_holdout(g, pid, rival) || self.faith_at_match_point(g, rival)
    }

    /// Whether `friendship-spares-the-converter` keeps `rival` out of a
    /// friendship on this seat. With this gene on a Score seat, only while
    /// its faith stands at match point: the Score seat founded no faith in 52
    /// games and holds its faith strike below match point
    /// (`score-seat-holds-its-faith-strikes`), so the friendship forgoes no
    /// war it would fight. Unchanged otherwise.
    pub(super) fn score_friends_spare_the_converter(
        &self,
        g: &Game,
        pid: usize,
        rival: usize,
    ) -> bool {
        self.friendship_spares_the_converter
            && self.friendship_would_shield_the_converter(g, pid, rival)
            && (!self.score_keeps_friends_on(g)
                // A Religious target keeps the exclusion as it was.
                || self.active_victory_target(g) == Some(VictoryTarget::Religion)
                || self.score_friend_faith_at_match_point(g, pid, rival))
    }

    /// Whether this gene holds a denouncement of `target`: on every seat it
    /// acts for ([`Self::score_keeps_friends_on`]), every one but the
    /// denouncement of the rival the seat's own Score campaign names
    /// (`score-seat-takes-what-pays`). False with the gene off or for a
    /// Domination target.
    pub(crate) fn score_friends_hold_the_denouncement(&self, g: &Game, target: usize) -> bool {
        self.score_keeps_friends_on(g)
            && self.score_keeps_friends_spares(g) != Some(target)
            && !self.domination_flank_spares_denouncement(g, target)
    }

    /// `score-seat-keeps-friends`: the live dialogue closer's lease, and the
    /// native players whose offers it refuses: the campaign's target and a
    /// converter whose faith stands at match point. `None` with the gene off
    /// or for another target.
    pub fn score_seat_keeps_friends_lease(&self, g: &Game, pid: usize) -> Option<Vec<usize>> {
        if !self.score_keeps_friends_on(g) {
            return None;
        }
        let mut spared: Vec<usize> = self.score_keeps_friends_spares(g).into_iter().collect();
        spared.extend(
            g.players
                .iter()
                .filter(|other| other.id != pid && other.is_major())
                // `edge-unit-rushes-from-the-capital`: the rush's target (every
                // major before one is named) keeps the refusal too. `false`
                // off the rush.
                .filter(|other| {
                    self.score_friends_spare_the_converter(g, pid, other.id)
                        || self.faith_war_v2_bars_pact(g, pid, other.id)
                        || self.culture_leader_bars_pact(g, pid, other.id)
                        || self.edge_rush_spares_friendship(g, other.id)
                        || self.domination_flank_spares(g, pid, other.id)
                })
                .map(|other| other.id)
                .filter(|id| !spared.contains(id))
                .collect::<Vec<_>>(),
        );
        Some(spared)
    }

    /// Fewest tiles between a city of ours and a city of `other`; `i32::MAX`
    /// when either holds none.
    pub(super) fn score_friend_distance(g: &Game, pid: usize, other: usize) -> i32 {
        let ours: Vec<Pos> = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| g.cities[&cid].pos)
            .collect();
        g.player_city_ids(other)
            .into_iter()
            .flat_map(|cid| {
                let theirs = g.cities[&cid].pos;
                ours.iter().map(move |pos| g.wdist(*pos, theirs))
            })
            .min()
            .unwrap_or(i32::MAX)
    }
}

#[cfg(test)]
mod tests;
