//! Whose city it is when its Loyalty is gone.
//!
//! Every turn a Free City adds to its tally, for each civilization, what presses
//! on it for that civilization: the Citizens of its cities near by, the Governors
//! that take Loyalty abroad (Amani as an Emissary, and all of the Mapuche's), and
//! Eleanor's Great Works. At no Loyalty it joins the one with the most. Two that
//! are level get nothing, and it stays free until one of them leads.
//!
//! A major civilization's city that falls goes to an Eleanor at once if the same
//! three together, on that turn alone, are more for her than for anyone else.
//!
//! `docs/FIDELITY.md`, "Who gets a city whose Loyalty is gone".

use super::*;

impl City {
    /// Whether `civilization`'s Citizens and Governors do not press on it: it
    /// was set free by them, or they would not have it when it asked to join.
    pub(super) fn is_immune_to(&self, civilization: usize) -> bool {
        self.freed_by == Some(civilization) || self.refused_by.contains(&civilization)
    }
}

impl Game {
    /// What presses on the city `cid` this turn for each other civilization, on
    /// top of what the `citizens` of [`Game::citizen_pressures`] do. The game
    /// counts a Citizen in full where he lives and for a tenth less with each
    /// tile; there he is ten.
    pub(super) fn claims_on_city(
        &self,
        cid: u32,
        citizens: BTreeMap<usize, f64>,
    ) -> BTreeMap<usize, f64> {
        let city = &self.cities[&cid];
        let toqui = self.toqui_reaches(city.owner);
        let mut claims = citizens;
        for pressure in claims.values_mut() {
            *pressure /= 10.0;
        }
        for player in &self.players {
            if player.id == city.owner || !player.alive || !player.is_major() {
                continue;
            }
            // Each of these is Loyalty the city loses, so it is below 0.
            let mut taken = self.court_loyalty(&self.courts_of(player.id, city.owner), city.pos);
            if !city.is_immune_to(player.id) {
                taken += self.governor_loyalty_abroad(player.id, city.owner, city.pos);
                let theirs = toqui.iter().position(|reach| reach.owner == player.id);
                if let Some(reach) = theirs {
                    taken += self.toqui_loyalty(&toqui[reach..=reach], city.pos, Some(city));
                }
            }
            if taken < 0.0 {
                *claims.entry(player.id).or_insert(0.0) -= taken;
            }
        }
        claims
    }

    /// The living major with the most on the tally of the Free City `cid`, or
    /// nobody while two are level.
    pub(super) fn free_city_chooses(&self, cid: u32) -> Option<usize> {
        let tally = &self.cities[&cid].free_city_pressure;
        let mut leader: Option<(usize, f64)> = None;
        let mut level = false;
        for (&owner, &pressed) in tally {
            let stands = |player: &Player| player.alive && player.is_major();
            if !self.players.get(owner).is_some_and(stands) {
                continue;
            }
            match leader {
                Some((_, most)) if pressed < most => {}
                Some((_, most)) if pressed == most => level = true,
                _ => {
                    leader = Some((owner, pressed));
                    level = false;
                }
            }
        }
        leader.filter(|_| !level).map(|(owner, _)| owner)
    }
}

#[cfg(test)]
mod tests;
