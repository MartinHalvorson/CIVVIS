//! The Religious, Nuclear and Betrayal Emergencies: what calls them, who may
//! join, and what they leave behind.
//!
//! `DLC/Expansion2/Data/Expansion1_Emergencies.xml` has a row of
//! `EmergencyAlliances` for each:
//!
//! | Kind | Called by | Who may join | Standard turns | Members must |
//! |---|---|---|---|---|
//! | `religious` | a spread that turns another faith's Holy City | founders of a religion, no friend or ally of the target | 30 | keep the city off the new faith for half the turns |
//! | `nuclear` | a nuclear weapon used on a city | no friend or ally of the target | 60 | take the target's Capital |
//! | `betrayal` | a war on a partner of an Alliance that reached level 2 | everyone | 60 | take the target's Capital |
//!
//! The Military Emergency's two tests, of its target and of its members, are
//! here as well.
//!
//! No row names the city of the last two. In four live Betrayal Emergencies
//! against us it was our Capital; the Nuclear one is read the same way.

use super::*;

/// `REQUIRES_HIGH_ALLIANCE_LEVEL_WITH_EMERGENCY_PLAYER_DATA`, `Level`.
const BETRAYED_ALLIANCE_LEVEL: i32 = 2;
/// `RELIGIOUS_EMERGENCY_TARGET_PRESSURE_REWARD`, `Amount` and `Range`.
const PRESSURE_BURST: f64 = 250.0;
const PRESSURE_BURST_RANGE: i32 = 9;
/// `NUCLEAR_` and `BACKSTAB_EMERGENCY_MEMBER_COMBAT_STRENGTH_*_REWARD`.
const STRENGTH_LOST: i64 = 3;
/// `BACKSTAB_EMERGENCY_TARGET_WAR_WEARINESS_REWARD`. The text promises less
/// weariness, but every row that lessens it is negative (Propaganda is -25)
/// and this one is +50, as Fascism's +20 is, which adds to it.
const BETRAYER_WEARINESS_PCT: f64 = 50.0;

/// What finished Emergencies left a player with, for the rest of the game.
#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Debug)]
pub struct EmergencyMarks {
    /// Combat Strength its units lose against each member of a Nuclear
    /// Emergency lost to them, unit against unit.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) nuclear_strength: BTreeMap<usize, i64>,
    /// The same for a Betrayal Emergency, against cities as well.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) betrayal_strength: BTreeMap<usize, i64>,
    /// The members of the Betrayal Emergencies it held out against.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub(super) withstood: BTreeSet<usize>,
    /// On a live board, what the host's running Emergencies against it take off
    /// its units against each member's units. `active_emergencies` is empty
    /// there: it would claim a city and scores the host does not name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) host_strength: BTreeMap<usize, i64>,
    /// Loyalty pressure each Citizen of its cities lost to failed Nuclear
    /// Emergencies.
    #[serde(default, skip_serializing_if = "is_unset_loss")]
    pub(super) loyalty_pressure_lost: i64,
}

fn is_unset_loss(loss: &i64) -> bool {
    *loss == 0
}

impl EmergencyMarks {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

impl Emergency {
    /// `WarOnTarget`: 0 for the Religious Emergency alone. The same row has
    /// `OpenBorders`, `ShareVis` and `RemovesWarState` at 0.
    pub(crate) fn is_a_war(&self) -> bool {
        emergency_is_a_war(&self.kind)
    }

    /// Whether its members see now what the others see (`ShareVis`).
    #[inline]
    pub(super) fn shares_sight(&self, turn: u32) -> bool {
        self.ends > turn && self.is_a_war()
    }

    #[inline]
    pub(super) fn shares_sight_with(&self, pid: usize, turn: u32) -> bool {
        self.shares_sight(turn) && self.members.contains(&pid)
    }

    /// Whether the crisis gives its members Movement in the target's land and
    /// takes Combat Strength off the target. `EmergencyBuffs` has the
    /// `*_MEMBER_MOVEMENT_BUFF` and `*_MEMBER_COMBAT_STRENGTH_*` rows for the
    /// Military, Nuclear and Betrayal Emergencies. The City-State Emergency's
    /// one row is `EMERGENCY_PREVENT_FREE_CITY_BUFF`, the city's Loyalty.
    /// The same three are won by taking the city (`GoalTrigger`
    /// `EMERGENCY_TRIGGER_TAKE_CITY`).
    pub(crate) fn arms_its_members(&self) -> bool {
        self.is_a_war() && self.kind != "city_state"
    }
}

/// Combat Strength a running Emergency takes off its target's units, attacking
/// and defending (`*_EMERGENCY_MEMBER_COMBAT_STRENGTH_ATTACK` and `_DEFEND`).
pub(crate) fn emergency_strength_loss(kind: &str) -> i64 {
    match kind {
        "betrayal" => 3,
        "military" | "nuclear" => 2,
        _ => 0,
    }
}

/// `LockoutTime` 10 of the Religious Emergency, from its end and against the
/// same target. Live ones that passed came back after 22 turns at the soonest,
/// refused ones after 17. The other three wait one turn.
const RELIGIOUS_LOCKOUT: u32 = 10;

fn religious_lockout_key(target: usize) -> String {
    format!("religious:{target}")
}

/// Whether it asks for Gold rather than for action against its target.
pub(crate) fn emergency_is_aid(kind: &str) -> bool {
    matches!(kind, "send_aid" | "send_military_aid")
}

/// Whether passing it sends its members to war.
pub(crate) fn emergency_is_a_war(kind: &str) -> bool {
    kind != "religious" && !emergency_is_aid(kind)
}

/// `EmergencyAlliances.Duration`, at Standard speed.
pub(super) fn emergency_turns(kind: &str) -> u32 {
    match kind {
        "nuclear" | "betrayal" => 60,
        _ => 30,
    }
}

pub(super) fn emergency_title(kind: &str) -> &'static str {
    match kind {
        "city_state" => "City-State Emergency",
        "religious" => "Religious Emergency",
        "nuclear" => "Nuclear Emergency",
        "betrayal" => "Betrayal Emergency",
        "send_aid" => "Aid Request",
        "send_military_aid" => "Military Aid Request",
        _ => "Military Emergency",
    }
}

impl Game {
    /// Whether the world can be asked to answer `target`: no Congress sits on
    /// a battlefield or before the Medieval Era. Nor does it answer anybody in
    /// a world played to its last civilization: the members of an Emergency
    /// make peace with one another and open their borders, and there every
    /// civilization stays at war with every other. Each nuclear strike on a
    /// city used to call one.
    pub(super) fn emergencies_are_heard_against(&self, target: usize) -> bool {
        !self.is_arena()
            && !self.plays_to_the_last_civ()
            && self.world_era >= 2
            && self.players[target].is_major()
    }

    /// `REQUIRES_EMERGENCY_TARGET_IS_WINNING`, a Military Emergency's test of
    /// its target: "leading in some victory type". Of 220 in live games 92 were
    /// called on the leader in score and 175 on the leader of a lane.
    pub(super) fn leads_a_victory(&self, pid: usize) -> bool {
        let rivals: Vec<usize> = self
            .players
            .iter()
            .filter(|player| player.id != pid && player.alive && player.is_major())
            .map(|player| player.id)
            .collect();
        let score = self.score(pid);
        if rivals.iter().all(|rival| self.score(*rival) <= score) {
            return true;
        }
        let lanes = |player: usize| {
            let races = self.victory_races(player, 0);
            // Everyone starts with a Capital, so its own says nothing.
            let taken = self
                .cities
                .values()
                .filter(|city| city.is_capital && city.owner == player)
                .filter(|city| city.original_owner != player)
                .count() as f64;
            [
                ("science", races.science),
                ("culture", races.culture),
                ("religious", races.religious),
                ("diplomatic", races.diplomatic),
                ("domination", taken),
            ]
        };
        let theirs: Vec<_> = rivals.iter().map(|rival| lanes(*rival)).collect();
        lanes(pid).iter().enumerate().any(|(index, (lane, mine))| {
            *mine > 0.0
                && self.victory_lane_open(lane)
                && theirs.iter().all(|rival| rival[index].1 <= *mine)
        })
    }

    /// `REQUIRES_EMERGENCY_TARGET_IS_ON_CONTINENT`, a Military Emergency's test
    /// of its members. A board without continents has only one.
    pub(super) fn has_a_city_on_the_continent_of(&self, pid: usize, city: u32) -> bool {
        let site = self.cities[&city].pos;
        self.map
            .get(site)
            .is_none_or(|tile| tile.continent.is_none())
            || self
                .player_city_ids(pid)
                .into_iter()
                .any(|own| self.same_continent(self.cities[&own].pos, site))
    }

    /// Everyone who may be asked to join against `target`. A friend or an ally
    /// of the target is left out (`REQUIRES_PLAYER_NOT_ALLY`,
    /// `REQUIRES_PLAYER_IS_NOT_EMERGENCY_TARGET_DECLARED_FRIEND`) of every kind
    /// but Betrayal, whose member set has neither.
    fn emergency_guests(&self, target: usize, kind: &str) -> BTreeSet<usize> {
        self.players
            .iter()
            .filter(|player| player.id != target && player.alive && player.is_major())
            .filter(|player| !self.same_team(player.id, target))
            .filter(|player| {
                kind == "betrayal"
                    || (!self.are_friends(player.id, target) && !self.are_allied(player.id, target))
            })
            .filter(|player| kind != "religious" || player.religion.is_some())
            .map(|player| player.id)
            .collect()
    }

    fn call_emergency(&mut self, kind: &str, target: usize, city: u32, religion: Option<String>) {
        let heard = |other: &str, against: usize, place: u32| {
            other == kind && against == target && place == city
        };
        if !self.emergencies_are_heard_against(target)
            || self
                .pending_emergencies
                .iter()
                .any(|proposal| heard(&proposal.kind, proposal.target, proposal.city))
            || self
                .active_emergencies
                .iter()
                .any(|emergency| heard(&emergency.kind, emergency.target, emergency.city))
        {
            return;
        }
        let eligible = self.emergency_guests(target, kind);
        if eligible.is_empty() {
            return;
        }
        let id = self.next_id;
        self.next_id += 1;
        self.pending_emergencies.push(EmergencyProposal {
            id,
            kind: kind.to_string(),
            target,
            city,
            original_owner: self.cities[&city].original_owner,
            eligible,
            requested: self.turn,
            religion,
            called_by: None,
        });
    }

    /// `EMERGENCY_TRIGGER_CONVERT_CITY`: `converter` turned `city` to
    /// `religion` "through a Religious Spread action". It counts if the city is
    /// the Holy City of another faith.
    pub(super) fn call_religious_emergency(&mut self, converter: usize, city: u32, religion: &str) {
        let desecrated = self.players.iter().any(|founder| {
            founder.id != converter
                && founder.holy_city == Some(city)
                && founder
                    .religion
                    .as_deref()
                    .is_some_and(|theirs| theirs != religion)
        });
        let locked = self
            .competition_lockout_until
            .get(&religious_lockout_key(converter))
            .is_some_and(|until| self.turn < *until);
        if desecrated && !locked {
            self.call_emergency("religious", converter, city, Some(religion.to_string()));
        }
    }

    /// `EMERGENCY_TRIGGER_NUKE_USED`: "used a nuclear weapon on a city".
    pub(super) fn call_nuclear_emergency(&mut self, attacker: usize) {
        if let Some(capital) = self.cities.palace_city_id(attacker) {
            self.call_emergency("nuclear", attacker, capital, None);
        }
    }

    /// `EMERGENCY_TRIGGER_WAR_DECLARED`, if the two once had an Alliance of
    /// level 2 or more.
    pub(super) fn call_betrayal_emergency(&mut self, declarer: usize, betrayed: usize) {
        if !self.players[betrayed].is_major() {
            return;
        }
        let points = self.players[declarer]
            .counters
            .get(&Self::alliance_points_key(betrayed))
            .copied()
            .unwrap_or(0);
        // The counter holds quarter points.
        if self.alliance_level(points as f64 / 4.0) < BETRAYED_ALLIANCE_LEVEL {
            return;
        }
        if let Some(capital) = self.cities.palace_city_id(declarer) {
            self.call_emergency("betrayal", declarer, capital, None);
        }
    }

    /// The requests `pid` may put to a Special Session now, for
    /// [`SPECIAL_SESSION_FAVOR`] each. One for aid is its target's to call, a
    /// hostile one anybody's who is asked to join. A call opens the session at
    /// the turn's end. In live games calls are blocked from the last special
    /// session's result until 15 turns later (`WC_PROPOSAL_BLOCKER_CONGRESS_LOCKOUT`),
    /// and until then a request waits. A seat in [`Game::congress_host_joiners`]
    /// calls none, as the live one.
    pub fn requests_open_to(&self, pid: usize) -> Vec<&EmergencyProposal> {
        if self.league_skips_special_session(pid) {
            return Vec::new();
        }
        let blocked = self.last_special_session > 0
            && self.turn + 1 < self.last_special_session + SPECIAL_SESSION_SPACING;
        if blocked
            || self.congress_host_joiners.contains(&pid)
            || self.players[pid].diplomatic_favor + f64::EPSILON < SPECIAL_SESSION_FAVOR
        {
            return Vec::new();
        }
        self.pending_emergencies
            .iter()
            .filter(|request| {
                let asks = if emergency_is_aid(&request.kind) {
                    request.target == pid
                } else {
                    request.eligible.contains(&pid) && self.has_met(pid, request.target)
                };
                // `LOC_WORLD_CONGRESS_TT_MAX_ONE_PROPOSAL`: one a target.
                asks && !self
                    .pending_emergencies
                    .iter()
                    .any(|other| other.called_by.is_some() && other.target == request.target)
            })
            .collect()
    }

    pub(super) fn do_call_special_session(&mut self, pid: usize, id: u32) -> Result<(), String> {
        if !self
            .requests_open_to(pid)
            .iter()
            .any(|request| request.id == id)
        {
            return Err("no such request can be put to a Special Session now".into());
        }
        self.players[pid].diplomatic_favor -= SPECIAL_SESSION_FAVOR;
        if let Some(request) = self.pending_emergencies.iter_mut().find(|r| r.id == id) {
            request.called_by = Some(pid);
        }
        Ok(())
    }

    /// `VotingBlockers`: the target of a hostile request may only vote against
    /// it, the one that asks for aid only for it, and nobody votes who was not
    /// asked or has not met the target. A seat in
    /// [`Game::congress_host_joiners`] votes on aid alone, as the live one.
    pub(super) fn emergency_vote_open_to(
        &self,
        pid: usize,
        proposal: &EmergencyProposal,
        choice: &str,
    ) -> bool {
        if self.league_skips_special_session(pid) {
            return false;
        }
        let choice = Self::congress_choice_parts(choice);
        let (support, oppose) = (choice == ("A", "support"), choice == ("B", "oppose"));
        if !emergency_is_aid(&proposal.kind) && self.congress_host_joiners.contains(&pid) {
            return false;
        }
        if pid == proposal.target {
            return if emergency_is_aid(&proposal.kind) {
                support
            } else {
                oppose
            };
        }
        (support || oppose)
            && proposal.eligible.contains(&pid)
            && self.has_met(pid, proposal.target)
    }

    /// Whether what called the Emergency still stands: the city follows the
    /// new faith, or the target holds it.
    pub(super) fn emergency_still_stands(&self, proposal: &EmergencyProposal) -> bool {
        if emergency_is_aid(&proposal.kind) {
            return true;
        }
        self.cities
            .get(&proposal.city)
            .is_some_and(|city| match &proposal.religion {
                Some(religion) => self.city_religion(city) == Some(religion.as_str()),
                None => city.owner == proposal.target,
            })
    }

    pub(super) fn lock_out_emergency(&mut self, emergency: &Emergency) {
        if emergency.kind == "religious" {
            self.competition_lockout_until.insert(
                religious_lockout_key(emergency.target),
                self.turn + RELIGIOUS_LOCKOUT,
            );
        }
    }

    /// Count the turn for each Religious Emergency whose city is off the new
    /// faith (`EMERGENCY_TRIGGER_CITY_RELIGIOUS_TURN`), and name those settled
    /// by it: won once the city has been off it for half the turns, lost as
    /// soon as too few turns are left for that. Of the 12 lost ones in live
    /// games, 20 turns long, nine closed on turn 11 and three on turn 13.
    pub(super) fn settle_religious_emergencies(&mut self) -> Vec<(u32, bool)> {
        let turn = self.turn;
        let mut settled = Vec::new();
        for index in 0..self.active_emergencies.len() {
            let emergency = &self.active_emergencies[index];
            let Some(religion) = &emergency.religion else {
                continue;
            };
            let Some(city) = self.cities.get(&emergency.city) else {
                continue;
            };
            let held = self.city_religion(city) != Some(religion.as_str());
            let emergency = &mut self.active_emergencies[index];
            emergency.turns_held += u32::from(held);
            let needed = (emergency.ends - emergency.started) / 2;
            let left = emergency.ends.saturating_sub(turn);
            if emergency.turns_held >= needed {
                settled.push((emergency.id, true));
            } else if emergency.turns_held + left < needed {
                settled.push((emergency.id, false));
            }
        }
        settled
    }

    /// `RELIGIOUS_EMERGENCY_MEMBER_RELIC_REWARD` and the Strength the target
    /// loses against a member of the other two.
    pub(super) fn reward_emergency_member(&mut self, emergency: &Emergency, member: usize) {
        match emergency.kind.as_str() {
            "religious" => {
                let era = self.world_era;
                self.grant_great_work(member, "relic", era, "religious_emergency");
            }
            "nuclear" | "betrayal" => {
                let marks = &mut self.players[emergency.target].emergency_marks;
                let lost = if emergency.kind == "nuclear" {
                    &mut marks.nuclear_strength
                } else {
                    &mut marks.betrayal_strength
                };
                *lost.entry(member).or_insert(0) += STRENGTH_LOST;
            }
            _ => {}
        }
    }

    /// What the target of one of the three keeps for holding out.
    pub(super) fn reward_emergency_target(&mut self, emergency: &Emergency) {
        match emergency.kind.as_str() {
            "religious" => {
                if let Some(religion) = &emergency.religion {
                    self.burst_of_pressure(emergency.city, religion);
                }
            }
            "nuclear" => {
                for member in &emergency.members {
                    self.players[*member].emergency_marks.loyalty_pressure_lost += 1;
                }
            }
            "betrayal" => self.players[emergency.target]
                .emergency_marks
                .withstood
                .extend(&emergency.members),
            _ => {}
        }
    }

    /// "The Target's Religion releases a burst of Pressure in all nearby
    /// cities."
    fn burst_of_pressure(&mut self, from: u32, religion: &str) {
        let Some(center) = self.cities.get(&from).map(|city| city.pos) else {
            return;
        };
        let reached: Vec<u32> = self
            .cities
            .values()
            .filter(|city| self.wdist(city.pos, center) <= PRESSURE_BURST_RANGE)
            .filter(|city| !self.observed_city_religion_markers.contains(&city.id))
            .map(|city| city.id)
            .collect();
        for cid in reached {
            let city = self.cities.get_mut(&cid).unwrap();
            *city.pressure.entry(religion.to_string()).or_insert(0.0) += PRESSURE_BURST;
        }
    }

    /// What Emergencies, running and past, take off the Strength `owner`'s
    /// units fight `opponent`'s units with. Every row of the running ones and
    /// the Nuclear reward ask for `REQUIRES_COMBAT_UNIT_VS_UNIT`.
    pub(super) fn emergency_strength_against_units(&self, owner: usize, opponent: usize) -> f64 {
        let mut lost = 0;
        for emergency in &self.active_emergencies {
            if emergency.ends > self.turn
                && emergency.target == owner
                && emergency.members.contains(&opponent)
            {
                lost += emergency_strength_loss(&emergency.kind);
            }
        }
        let marks = &self.players[owner].emergency_marks;
        for held in [&marks.nuclear_strength, &marks.host_strength] {
            if !held.is_empty() {
                lost += held.get(&opponent).copied().unwrap_or(0);
            }
        }
        -(lost as f64)
    }

    /// The Betrayal reward has no such requirement, so it counts in an attack
    /// on a member's city too.
    pub(super) fn betrayal_strength_against(&self, owner: usize, opponent: usize) -> f64 {
        let past = &self.players[owner].emergency_marks.betrayal_strength;
        if past.is_empty() {
            return 0.0;
        }
        -(past.get(&opponent).copied().unwrap_or(0) as f64)
    }

    /// `REQUIRES_PLAYER_AT_WAR_WITH_EMERGENCY_MEMBER`, then `Overall`: a war
    /// with one of them raises the weariness of every blow.
    pub(super) fn betrayer_weariness_pct(&self, pid: usize) -> f64 {
        let withstood = &self.players[pid].emergency_marks.withstood;
        if withstood.iter().any(|member| self.is_at_war(pid, *member)) {
            BETRAYER_WEARINESS_PCT
        } else {
            0.0
        }
    }

    /// `BACKSTAB_EMERGENCY_MEMBER_TRADING_BUFF`: Production on a Trade Route
    /// from one member to another while the Emergency lasts.
    pub(super) fn emergency_route_production(&self, origin: usize, destination: usize) -> f64 {
        2.0 * self
            .active_emergencies
            .iter()
            .filter(|emergency| {
                emergency.kind == "betrayal"
                    && emergency.ends > self.turn
                    && emergency.members.contains(&origin)
                    && emergency.members.contains(&destination)
            })
            .count() as f64
    }
}

#[cfg(test)]
mod tests;
