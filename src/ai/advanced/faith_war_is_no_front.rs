//! `faith-war-is-no-front`: the war `faith-war-before-the-flip` opens to
//! condemn a founder's spreaders stays open, but its rival is not a front:
//! the campaign target is chosen as though that war were not running, the
//! one-war front is appointed among the other enemies, and the war does not
//! count as the one already being fought when the plan's target is declared
//! on (`major_wars` and `one_war_holds_declaration`).
//!
//! **Why (live Emperor, the 45 pin-era games of 2026-10-18).** 51 of the 106
//! war periods that began between turns 60 and 170 were faith wars. The
//! journal opens them "defensive, no siege", yet as the only war they are
//! the only active front, and the campaign aimed at their rival on 810 of
//! 1,023 campaign turns. They took 8 cities in 51 wars, 1.0 per 100 campaign
//! turns, against 6.4 for the wars we declared to conquer (23 cities in
//! 16). None captured a city with the rival 15 or more tiles away or at our
//! power or above. civvis-20261018T105455Z marched 24 units on Lisbon,
//! 14-24 tiles out behind the Inca's closed borders, from the faith war of
//! turn 104; Lisbon walled up by 129, nothing was taken, and the adjacent
//! Inca, at a sixth of our power by 150, took the capital at 180. The one
//! domination win (090059Z) declared its own war on adjacent America.
//!
//! **Version 2** (`faith-war-is-no-front-2`) also exempts the war a religious
//! interception opened (`religious_interception_war`) and a war on a major
//! none of whose cities we have located. civvis-20261018T115456Z, the first
//! game under version one, opened an interception on the Khmer "as its last
//! holdout" at turn 78; the campaign read "already at war; no city objective
//! yet" until the Khmer won on Culture at 144, while India, three cities
//! beside us at 33-40 power against our 591-646, was never attacked.
//!
//! **Its city-states are no front either.** A Suzerain's city-states join its
//! wars. With the rival set aside they were the only enemies left, so the
//! campaign turned to them: in the Hot Seat games of 2026-12-17 to 25 against
//! RHAI v5, 17 of 111 seats aimed one at a city-state, 13 of them after a faith
//! strike, up to 46 tiles away, and none took it. In
//! rhai5-ffa-20261225T042810Z the Khmer struck the Netherlands at turn 111, sent
//! 15 units toward La Venta, 37 tiles off, at 115, and Mali, twice their power,
//! declared war at 117.
//!
//! Off, nothing changes.

use super::*;

impl AdvancedAi {
    /// The rivals at war with us that are no front: the faith war's, the one
    /// fought over its Culture race (`advanced/culture_leader_war.rs`), and
    /// under version 2 the religious interception's and every major none of
    /// whose cities we have located. Empty with both versions off.
    pub(super) fn no_front_rivals(&self, g: &Game, pid: usize) -> Vec<usize> {
        let mut exempt: Vec<usize> = Vec::new();
        if self.faith_strike_wipes_the_spreaders || self.fights_the_converter() {
            if let Some(war) = self.faith_war_before_the_flip_war.as_ref() {
                exempt.push(war.rival);
            }
        }
        exempt.extend(self.culture_leader_at_war(g, pid));
        exempt.retain(|rival| g.is_at_war(pid, *rival));
        // `prey-war-is-kept`: a faith war on prey is a front. See
        // `advanced/prey_war_is_kept.rs`.
        exempt.retain(|rival| !self.prey_faith_war_is_a_front(g, pid, *rival));
        // `open-city-is-the-objective`: a war whose rival has an open city
        // our takers can take is a front. See
        // `advanced/open_city_objective.rs`.
        exempt.retain(|rival| !self.open_city_war_is_a_front(g, pid, *rival));
        exempt.sort_unstable();
        exempt.dedup();
        exempt
    }

    /// `enemies` less [`Self::no_front_rivals`] and the city-states of which
    /// one of them is Suzerain; unchanged with both versions off or no such
    /// war running.
    pub(super) fn without_faith_war(
        &self,
        g: &Game,
        pid: usize,
        mut enemies: Vec<usize>,
    ) -> Vec<usize> {
        let exempt = self.no_front_rivals(g, pid);
        if exempt.is_empty() {
            return enemies;
        }
        enemies.retain(|enemy| {
            let master = g.players[*enemy]
                .is_minor
                .then(|| g.suzerain_of(*enemy))
                .flatten();
            !exempt.contains(enemy) && !master.is_some_and(|master| exempt.contains(&master))
        });
        enemies
    }
}

#[cfg(test)]
mod tests;
