//! Enemy of my enemy: a threat that hurts a rival more than us is left
//! standing, and the city-states and majors on the far side of a rival are
//! the ones worth courting.
//!
//! ★★★ EVERY CAMP CLEAR READ THE CAMP AS OURS TO CLEAR. A barbarian camp's
//! Scout reports the nearest major settlement or walker it sees and the
//! camp raises its party against that report (`Game::barbarian_scout_phase`),
//! so a camp whose nearest major city is a rival's raids the rival, not us —
//! and five deliberate clears took it down anyway: the adjacent clear
//! (`clear_adjacent_empty_barbarian_camp`), the camp errand
//! (`camp_bounty_target`), the barbarian-response threat list
//! (`barbarian_response_objective`), the near-home chase (`nearest_enemy`)
//! and the presence alarm that admits the barbarian seat to the enemy list
//! at all (`barbarian_presence_at_home_inner`). Each measured the camp's
//! distance from OUR cities only. Likewise the envoy scorer's place term
//! (`flip-nearby-city-states`, since removed) and the alliance partner score
//! (`propose_strategic_alliance`) read a city-state's or a major's place
//! against our own cities: the one ACROSS a rival — the front that rival
//! cannot cover while facing us — scored nothing for being there. The
//! operator's rule (2026-08-25): *enemy of my enemy is my friend — create
//! and don't remove threats that asymmetrically impact neighbouring civs;
//! if a barbarian camp is more of a problem for my neighbours, leave it
//! that way; aligning city-states and neighbours on the far side of enemy
//! civs is generally a great strategy.*
//!
//! What the gene does, all of it inert while the flag is off:
//!
//! 1. **The neighbours' camps stand.** A camp is a neighbour's problem when
//!    a living major we are not allied with has a city strictly nearer it
//!    than any of ours and the camp is outside our own worked ring
//!    ([`ENEMY_OF_MY_ENEMY_HOME_RING`] — inside it the raiders pillage us
//!    whoever they were raised against). All five clears above skip such a
//!    camp (`BasicAi::camp_is_a_neighbours_problem`); a raider that does
//!    walk into our home ring is still answered, because the raider clause
//!    of every one of those gates is untouched.
//! 2. **Envoys across the rival.** One more term in `advanced_envoys`: a
//!    city-state on the far side of a rival — within
//!    [`ENEMY_OF_MY_ENEMY_CITY_STATE_RADIUS`] of the rival's cities, nearer
//!    the rival than us, and farther from us than the rival is — is worth
//!    [`ENEMY_OF_MY_ENEMY_CITY_STATE_BASE`] plus its proximity to the rival,
//!    plus [`ENEMY_OF_MY_ENEMY_RIVAL_CLIENT`] when the rival is its suzerain
//!    (a client it loses and a front it gains: a suzerain's clients fight
//!    its wars) or [`ENEMY_OF_MY_ENEMY_OPEN_CITY_STATE`] when nobody holds
//!    it; doubled for an enemy (at war, or the plan's target), amortised
//!    over the envoys the suzerainty still needs, zero for one we hold
//!    securely.
//! 3. **Alliances across the rival.** `propose_strategic_alliance` keeps its
//!    cadence and its kind, but a candidate partner with a city on a rival's
//!    far side scores [`ENEMY_OF_MY_ENEMY_PARTNER`] more (doubled for an
//!    enemy, plus [`ENEMY_OF_MY_ENEMY_PARTNER_AT_WAR`] when the partner is
//!    already fighting that rival).
//! 4. **A rival's joint war against its far side is refused.** An incoming
//!    `joint_war_target` from a rival, aimed at a major on that rival's far
//!    side, is priced [`ENEMY_OF_MY_ENEMY_JOINT_WAR_REFUSAL`] lower — unless
//!    the target is our own plan's target or already our enemy, when the
//!    stock valuation stands.
//!
//! "Rival" is read the same way everywhere ([`AdvancedAi::enemy_of_my_enemy_rivals`]):
//! a met, living major that is neither our friend nor our ally, weighted 2
//! as an enemy (at war with us, or the plan's target) and 1 as a neighbour
//! (a city within `CAMPAIGN_REACH` of one of ours); a major beyond reach and
//! at peace is nobody's concern.
//!
//! Counters: `eoe:camps_left` (an adjacent clear declined),
//! `eoe:envoys` (an envoy sent where this term was positive),
//! `eoe:partners` (an alliance proposed to a partner this term favoured).

use super::AdvancedAi;

/// A camp this close to one of our cities is our problem whatever its
/// scout reports: the third ring is the worked ring, and a raider raised
/// beside it pillages us on the way to anyone.
pub(crate) const ENEMY_OF_MY_ENEMY_HOME_RING: i32 = 3;

impl AdvancedAi {
    /// The gene's flag, read from the base controller that owns the camp
    /// clears. See `BasicAi::enemy_of_my_enemy`.
    pub fn enemy_of_my_enemy(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {

    use super::super::AdvancedAi;

    fn eoe_ai() -> AdvancedAi {
        let ai = AdvancedAi::new();
        ai
    }
}
