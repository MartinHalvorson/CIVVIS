//! The follower beliefs an Indian city gains from religions that are not its
//! majority.
//!
//! Dharma, which both of India's leaders have, carries
//! `TRAIT_GAINS_ALL_FOLLOWER_BELIEFS`
//! (`MODIFIER_PLAYER_GAINS_ALL_FOLLOWER_BELIEFS`): a city India owns has the
//! follower belief of every religion with a follower there. Its majority
//! religion pays all of its beliefs, as in anyone's city; the others add their
//! follower belief alone, never a founder, enhancer or worship belief.
//!
//! Every city's yields are asked for these beliefs, so the question a city of
//! any other civilization answers is one comparison of its owner's name.

use super::*;

#[cfg(test)]
mod tests;

impl Game {
    /// Whether `pid`'s cities have the follower belief of every religion with
    /// a follower in them. Yields kept from one look to the next have to know:
    /// such a city changes with its followers, not with its majority alone.
    #[inline]
    pub(super) fn gains_every_follower_belief(&self, pid: usize) -> bool {
        let player = &self.players[pid];
        player.civ == "India" && !player.is_minor && !player.is_barbarian
    }

    /// The religions with at least one follower in `city`.
    pub(super) fn religions_followed_in<'a>(
        &'a self,
        city: &'a City,
    ) -> impl Iterator<Item = &'a str> + 'a {
        city.pressure
            .keys()
            .map(String::as_str)
            .filter(move |religion| self.religious_followers_in_city(city, religion) >= 1.0)
    }

    /// What the religions that are not `city`'s majority add to `effect`. Zero
    /// outside India.
    #[inline]
    pub(super) fn minority_follower_belief_effect(&self, city: &City, effect: Name) -> f64 {
        if self.gains_every_follower_belief(city.owner) {
            self.minority_follower_belief_effect_in_india(city, effect)
        } else {
            0.0
        }
    }

    #[cold]
    #[inline(never)]
    fn minority_follower_belief_effect_in_india(&self, city: &City, effect: Name) -> f64 {
        let mut total = 0.0;
        self.each_minority_follower_belief(city, |_, belief| {
            total += belief.effects.get_name(effect).unwrap_or(0.0);
        });
        total
    }

    /// Show `visit` each follower belief of the religions that have a follower
    /// in `city` and are not its majority. The caller has asked
    /// [`Game::gains_every_follower_belief`].
    #[cold]
    #[inline(never)]
    pub(super) fn each_minority_follower_belief(
        &self,
        city: &City,
        mut visit: impl FnMut(Name, &crate::rules::BeliefSpec),
    ) {
        let majority = self.city_religion(city);
        for religion in self.religions_followed_in(city) {
            if Some(religion) == majority {
                continue;
            }
            let Some(founder) = self.religion_founder(religion) else {
                continue;
            };
            for &belief in &self.players[founder].religion_beliefs {
                if let Some(spec) = self.rules.beliefs.follower.get_interned(belief) {
                    visit(belief, spec);
                }
            }
        }
    }
}
