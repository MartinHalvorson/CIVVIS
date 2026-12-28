//! What five civilizations' traits do in somebody else's cities: the posts
//! their Traders leave, the Loyalty their works and kills take, and who gets
//! the city in the end.
//!
//! - **Mongolia**, `TRAIT_CIVILIZATION_MONGOLIAN_ORTOO`: a Trading Post stands
//!   in the destination as the Trade Route starts, and a post in a
//!   civilization's city is a level of Diplomatic Visibility of it.
//! - **Kublai Khan** of either civilization, `TRAIT_LEADER_KUBLAI`: a random
//!   Eureka and Inspiration for the first post in each civilization.
//! - **Eleanor** of either civilization, `TRAIT_LEADER_ELEANOR_LOYALTY`: each
//!   Great Work of hers takes 1 Loyalty a turn from every foreign city within
//!   ten tiles, and a city that falls to her pressure is hers at once, never a
//!   Free City.
//! - **Lautaro**, `TRAIT_LEADER_LAUTARO_ABILITY`: a kill inside an enemy city's
//!   borders takes 20 Loyalty from it, 40 if its owner is in a Golden Age.
//!   BBG takes 15 and 30 respectively.
//! - **Mvemba a Nzinga**, `TRAIT_LEADER_RELIGIOUS_CONVERT`: an Apostle of the
//!   city's religion with each M'banza and Theater Square. He builds no Holy
//!   Site and attracts no Great Prophet (`ExcludedDistricts`,
//!   `ExcludedGreatPersonClasses`). His share in the beliefs of his cities'
//!   religion is in `game/borrowed_beliefs.rs`.
//! - **The Maori**, `TRAIT_CIVILIZATION_MAORI_MANA`: no Great Writer.
//! - **Teddy Roosevelt (Rough Rider)**, `ROOSEVELT_COROLLARY`: an Envoy counts
//!   twice at a city-state that a Trade Route joins to one of his cities.
//! - **Cyrus**, `TRAIT_ADDITIONAL_MARTIAL_LAW`: a garrison in an occupied city
//!   is worth 5 Loyalty more.
//!
//! `docs/FIDELITY.md`, "Mongolian posts, Eleanor's court and Lautaro's kills",
//! has what was measured and what follows the rows alone.

use super::*;

/// `IDENTITY_NEARBY_GREATWORKS`, and `CITIZEN_IDENTITY_GREAT_WORK_RADIUS_CUTOFF`:
/// the text says nine tiles, but the tenth counts, as it does for a Governor.
const COURT_LOYALTY_PER_WORK: f64 = 1.0;
const COURT_RADIUS: i32 = 10;
/// `TRAIT_DIMINISH_LOYALTY_IN_ENEMY_CITY`: `Amount`, `AdditionalGoldenAge`.
const KILL_LOYALTY: f64 = 20.0;
const BBG_KILL_LOYALTY: f64 = 15.0;
/// `TRAIT_ADDITIONAL_MARTIAL_LAW`.
const EXTRA_MARTIAL_LAW: f64 = 5.0;

impl Game {
    /// Whether the game was seen to seat one of `leaders` as `pid`.
    fn seats_one_of(&self, pid: usize, leaders: [&str; 2]) -> bool {
        self.observed_leader_types
            .get(&pid)
            .is_some_and(|leader| leaders.contains(&leader.as_str()))
    }

    fn holds_court(&self, pid: usize) -> bool {
        self.seats_one_of(pid, ["LEADER_ELEANOR_ENGLAND", "LEADER_ELEANOR_FRANCE"])
    }

    /// `TRAIT_IMMEDIATE_TRADING_POST`, as a route to `dest` starts. A live
    /// board leaves the post, and the boosts it may bring, to the host.
    pub(super) fn plant_ortoo_post(&mut self, pid: usize, dest: u32) {
        let host_runs = pid == MIRRORED_SEAT && !self.host_observed.is_empty();
        if self.owns_civ_unique(pid, "Mongolia") && !host_runs {
            self.establish_trading_post(pid, dest);
        }
    }

    /// `TRAIT_TRADING_POST_TECH_BOOST` and `_CIVIC_BOOST`, for the first post
    /// in one more civilization.
    pub(super) fn boost_from_first_post(&mut self, pid: usize) {
        if self.seats_one_of(
            pid,
            ["LEADER_KUBLAI_KHAN_CHINA", "LEADER_KUBLAI_KHAN_MONGOLIA"],
        ) {
            self.grant_random_boosts(pid, 1, true);
            self.grant_random_boosts(pid, 1, false);
        }
    }

    /// `ADJUST_DUPLICATE_INFLUENCE_TOKEN_WHEN_TRADE_ROUTE_TO`: how much more an
    /// Envoy of `pid`'s counts at `minor`. The game takes a route from the
    /// city-state as well as one to it.
    pub(super) fn corollary_envoys(&self, pid: usize, minor: usize) -> i64 {
        let leader = self.observed_leader_types.get(&pid);
        if leader.is_none_or(|leader| leader != "LEADER_T_ROOSEVELT_ROUGHRIDER") {
            return 0;
        }
        i64::from(self.trades_with_minor(pid, minor))
    }

    pub(in crate::game) fn trades_with_minor(&self, pid: usize, minor: usize) -> bool {
        let joins = |route: &TradeRoute| {
            let to = self.cities.owner_of(route.dest);
            to == Some(minor) && route.owner == pid || to == Some(pid) && route.owner == minor
        };
        self.routes.iter().any(joins)
    }

    /// `TRAIT_TRADING_POST_DIPLO_VISIBILITY`: what a post in one of `target`'s
    /// cities shows `source`, which outlasts the route.
    pub(super) fn trading_post_visibility(&self, source: usize, target: usize) -> f64 {
        if self.owns_civ_unique(source, "Mongolia")
            && self.players[source]
                .counters
                .contains_key(&format!("trading_post_in:{target}"))
        {
            1.0
        } else {
            0.0
        }
    }

    /// Every city of an Eleanor's that weighs on `pid`'s cities, with what it
    /// takes a turn.
    pub(super) fn courts_against(&self, pid: usize) -> Vec<(Pos, f64)> {
        (0..self.players.len())
            .flat_map(|holder| self.courts_of(holder, pid))
            .collect()
    }

    /// The same of one civilization's, which is none unless it is an Eleanor
    /// that has met `pid`.
    pub(super) fn courts_of(&self, holder: usize, pid: usize) -> Vec<(Pos, f64)> {
        if holder == pid
            || !self.holds_court(holder)
            || !self.players[holder].alive
            || self.shuts_out_pressure(pid, holder)
            || self.known_strangers(holder, pid)
        {
            return Vec::new();
        }
        let mut courts = Vec::new();
        for (cid, works) in self.housed_great_works(holder).iter() {
            let works: usize = works.values().sum();
            if let Some(city) = self.cities.get(cid).filter(|_| works > 0) {
                courts.push((city.pos, works as f64 * COURT_LOYALTY_PER_WORK));
            }
        }
        courts
    }

    pub(super) fn court_loyalty(&self, courts: &[(Pos, f64)], pos: Pos) -> f64 {
        -courts
            .iter()
            .filter(|(court, _)| self.wdist_capped(*court, pos, COURT_RADIUS) <= COURT_RADIUS)
            .map(|(_, taken)| taken)
            .sum::<f64>()
    }

    /// `SKIP_FREE_CITY`: the Eleanor a city out of Loyalty goes straight to,
    /// which is one that presses on it harder than any other civilization.
    pub(super) fn court_claims(&self, pressure: &BTreeMap<usize, f64>) -> Option<usize> {
        pressure
            .iter()
            .max_by(|(left_owner, left), (right_owner, right)| {
                left.total_cmp(right)
                    .then_with(|| right_owner.cmp(left_owner))
            })
            .map(|(owner, _)| *owner)
            .filter(|owner| self.holds_court(*owner))
    }

    /// Whether any seat could take a city by [`Game::court_claims`].
    pub(super) fn somebody_holds_court(&self) -> bool {
        !self.observed_leader_types.is_empty()
            && self
                .players
                .iter()
                .any(|player| player.alive && self.holds_court(player.id))
    }

    /// `TRAIT_DIMINISH_LOYALTY_IN_ENEMY_CITY`, as `attacker` defeats a unit at
    /// `fallen`.
    pub(super) fn shake_city_with_a_kill(&mut self, attacker: usize, fallen: Pos) {
        if !self.owns_civ_unique(attacker, "Mapuche") {
            return;
        }
        let Some(cid) = self.map.get(fallen).and_then(|tile| tile.owner_city) else {
            return;
        };
        let Some(owner) = self.cities.get(&cid).map(|city| city.owner) else {
            return;
        };
        if owner == attacker || !self.is_at_war(attacker, owner) {
            return;
        }
        let golden = matches!(self.players[owner].age.as_str(), "golden" | "heroic");
        // Amount and AdditionalGoldenAge are equal in both data sets.
        let loss = if self.base_ruleset.uses_bbg() {
            BBG_KILL_LOYALTY
        } else {
            KILL_LOYALTY
        };
        let taken = if golden { 2.0 * loss } else { loss };
        let city = self.cities.get_mut(&cid).unwrap();
        city.loyalty = (city.loyalty - taken).max(0.0);
    }

    /// A Kongo not seen to be Nzinga Mbande's is Mvemba a Nzinga's.
    pub(super) fn seats_mvemba(&self, pid: usize) -> bool {
        self.owns_civ_unique(pid, "Kongo")
            && self
                .observed_leader_types
                .get(&pid)
                .is_none_or(|leader| leader == "LEADER_MVEMBA")
    }

    /// `ExcludedDistricts`, which has the one row.
    pub(super) fn leader_never_builds(&self, pid: usize, district: Name) -> bool {
        self.seats_mvemba(pid) && self.district_is_family(district, crate::name!("holy_site"))
    }

    /// `ExcludedGreatPersonClasses`. Points of such a class still come in, and
    /// are paid out as Faith like those of a class with nobody left.
    pub(super) fn leader_never_attracts(&self, pid: usize, kind: &str) -> bool {
        match kind {
            "prophet" => self.seats_mvemba(pid),
            "writer" => self.owns_civ_unique(pid, "Maori"),
            _ => false,
        }
    }

    /// `TRAIT_FREE_APOSTLE_FINISH_MBANZA` and `_THEATER_DISTRICT`. A city of no
    /// religion has none to send an Apostle of.
    pub(super) fn send_convert_apostle(&mut self, pid: usize, cid: u32, district: Name) {
        let wanted = district == crate::name!("mbanza")
            || self.district_is_family(district, crate::name!("theater_square"));
        if !wanted || !self.seats_mvemba(pid) || self.city_religion(&self.cities[&cid]).is_none() {
            return;
        }
        self.place_new_unit("apostle", pid, self.cities[&cid].pos);
    }

    /// What a garrison adds in a city `pid` occupies, beyond everybody's +8:
    /// Cyrus's trait, and what the game's difficulty gives or takes from a
    /// person. A seat dealt its own cheat level is on the AI's side of that.
    pub(super) fn extra_martial_law(&self, pid: usize) -> f64 {
        let by_difficulty = if self.is_human_seat(pid)
            && self.takes_handicap(pid)
            && self.seat_cheat_level(pid).is_none()
        {
            self.difficulty_spec().human_garrison_loyalty
        } else {
            0.0
        };
        let cyrus = self.owns_civ_unique(pid, "Persia")
            && self
                .observed_leader_types
                .get(&pid)
                .is_none_or(|leader| leader == "LEADER_CYRUS");
        if cyrus {
            by_difficulty + EXTRA_MARTIAL_LAW
        } else {
            by_difficulty
        }
    }
}

#[cfg(test)]
mod tests;
