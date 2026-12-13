//! Observed Online Congress clock. Opening is the turn the players cast
//! their votes. Results arrive at the start of the following world turn.

use super::*;

#[cfg(test)]
mod tests;

impl Game {
    pub(in crate::game) fn online_congress(&self) -> bool {
        self.game_speed == GameSpeed::Online
    }

    pub(in crate::game) fn congress_vote_deadline(&self) -> u32 {
        self.turn
            + if self.online_congress() {
                1
            } else {
                self.standard_duration(5)
            }
    }

    pub(super) fn initialize_online_congress(&mut self) {
        if self.next_regular_congress.is_some() || self.world_era < 2 {
            return;
        }
        let period = self.standard_duration(30);
        // Older saves have no scheduled date. Respect an open regular
        // session or the expiry already attached to a law. With no such
        // evidence, keep their next calendar opening until a session runs.
        let regular = self.congress.as_ref().filter(|s| {
            s.resolutions
                .iter()
                .any(|r| Self::emergency_id_from_resolution(&r.id).is_none())
        });
        let next = if let Some(session) = regular {
            session.convened + period
        } else if self.world_era == 2 && self.world_era_since == self.turn {
            self.turn
        } else if let Some(expires) = self
            .active_congress_effects
            .iter()
            .map(|r| r.expires)
            .filter(|&t| t > self.turn)
            .max()
        {
            expires - 1
        } else {
            self.turn.next_multiple_of(period)
        };
        self.next_regular_congress = Some(next);
    }

    pub(super) fn open_online_congress_if_due(&mut self) {
        if self.world_era < 2 || self.next_regular_congress.is_none_or(|day| day > self.turn) {
            return;
        }
        if let Some(special) = &self.congress {
            // A real Special Session used this round. The old laws stand
            // until the delayed regular result. An expired request never
            // opens a session and therefore cannot move the clock.
            for effect in &mut self.active_congress_effects {
                if effect.expires == self.turn + 1 {
                    effect.expires = special.closes + 1;
                }
            }
            self.next_regular_congress = Some(special.closes);
        } else {
            self.convene_congress();
        }
    }
}
