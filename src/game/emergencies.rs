//! The Religious, Nuclear and Betrayal Emergencies: what calls them, who may
//! join, and what they leave behind.
//!
//! `DLC/Expansion2/Data/Expansion1_Emergencies.xml` has a row of
//! `EmergencyAlliances` for each:
//!
//! | Kind | Called by | Who may join | Standard turns | Members must |
//! |---|---|---|---|---|
//! | `religious` | another faith taking a Holy City | founders of a religion, no friend or ally of the target | 30 | keep the city off the new faith for more than half the turns |
//! | `nuclear` | a nuclear weapon used on a city | no friend or ally of the target | 60 | see the target lose its Capital |
//! | `betrayal` | a war on a partner of an Alliance that reached level 2 | everyone | 60 | see the target lose its Capital |
//!
//! The Military and City-State Emergencies are called in `game.rs`
//! (`request_city_capture_emergency`). What all of them share is here: who is
//! asked, when nobody is, which city it is about, and how it ends. No row says
//! those; they are read in the installed game's library, with the live log
//! beside it (`docs/FIDELITY.md`, "How an Emergency is called and won").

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
    /// On a live board, its cities the host's running war Emergencies are about.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub(crate) host_cities: BTreeSet<Pos>,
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

/// `EmergencyAlliances.LockoutTime`, in turns at every speed.
fn emergency_lockout(kind: &str) -> u32 {
    match kind {
        "religious" => 10,
        "send_aid" | "send_military_aid" => 30,
        _ => 1,
    }
}

fn emergency_lockout_key(kind: &str, target: usize) -> String {
    format!("{kind}:{target}")
}

/// Kept as long, for each who took part in it.
fn emergency_member_key(target: usize, member: usize) -> String {
    format!("joined:{target}:{member}")
}

/// The fewest who must be there to be asked, for aid as well. One of them may
/// then join alone.
pub(super) const FEWEST_ASKED: usize = 2;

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
        self.rules.parameters.emergencies
            && !self.is_arena()
            && !self.plays_to_the_last_civ()
            && self.world_era >= 2
            && self.players[target].is_major()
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

    /// Everyone who may be asked to join against `target`, or to help it: who
    /// has met it and, unless it is for aid, is not on its team. A friend or an
    /// ally of the target is left out (`REQUIRES_PLAYER_NOT_ALLY`,
    /// `REQUIRES_PLAYER_IS_NOT_EMERGENCY_TARGET_DECLARED_FRIEND`) of every
    /// hostile kind but Betrayal, whose member set has neither.
    pub(super) fn emergency_guests(&self, target: usize, kind: &str) -> BTreeSet<usize> {
        let aid = emergency_is_aid(kind);
        self.players
            .iter()
            .filter(|player| player.id != target && player.alive && player.is_major())
            .filter(|player| self.has_met(player.id, target))
            .filter(|player| aid || !self.same_team(player.id, target))
            .filter(|player| {
                aid || kind == "betrayal"
                    || (!self.are_friends(player.id, target) && !self.are_allied(player.id, target))
            })
            .filter(|player| kind != "religious" || player.religion.is_some())
            .map(|player| player.id)
            .collect()
    }

    /// Whether `target` answers for an Emergency of this kind already, waiting,
    /// running or over for less than its lockout: there is one of a kind for
    /// each target, about whichever city.
    fn answers_for_one_already(&self, kind: &str, target: usize) -> bool {
        self.pending_emergencies
            .iter()
            .any(|request| request.kind == kind && request.target == target)
            || self
                .active_emergencies
                .iter()
                .any(|emergency| emergency.kind == kind && emergency.target == target)
            || self.locked_out(&emergency_lockout_key(kind, target))
    }

    fn locked_out(&self, key: &str) -> bool {
        self.competition_lockout_until
            .get(key)
            .is_some_and(|until| self.turn < *until)
    }

    /// Whether `taker` may have a Military Emergency called on it for a city of
    /// `loser`: not while it answers for one of any kind itself, a request for
    /// aid among them, nor while it takes part in one about `loser`.
    pub(super) fn conquest_may_be_answered(&self, taker: usize, loser: usize) -> bool {
        const KINDS: [&str; 7] = [
            "military",
            "city_state",
            "religious",
            "nuclear",
            "betrayal",
            "send_aid",
            "send_military_aid",
        ];
        !KINDS
            .iter()
            .any(|kind| self.answers_for_one_already(kind, taker))
            && !self
                .active_emergencies
                .iter()
                .any(|emergency| emergency.target == loser && emergency.members.contains(&taker))
            && !self.running_competitions().any(|running| {
                running.target == Some(taker)
                    || (running.target == Some(loser) && running.members.contains(&taker))
            })
            && !self.locked_out(&emergency_member_key(loser, taker))
    }

    /// Put a request to the world, if it can be heard and enough are there to
    /// be asked. Who calls a Special Session for it is up to them
    /// ([`Game::requests_open_to`]).
    pub(super) fn call_emergency(
        &mut self,
        kind: &str,
        target: usize,
        city: u32,
        religion: Option<String>,
        eligible: BTreeSet<usize>,
    ) {
        if !self.emergencies_are_heard_against(target)
            || self.answers_for_one_already(kind, target)
            || eligible.len() < FEWEST_ASKED
        {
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
            taken_from: self.cities[&city].occupied_from,
        });
    }

    /// `EMERGENCY_TRIGGER_CONVERT_CITY`: most of `city` follows `religion` now,
    /// by a spread or by pressure. It counts if the city is the Holy City of
    /// another faith and still its founder's, and is called on the one who
    /// founded the new faith, whoever brought it there.
    pub(super) fn call_religious_emergency(&mut self, city: u32, religion: &str) {
        let owner = self.cities[&city].owner;
        let desecrated = self.players[owner].holy_city == Some(city)
            && self.players[owner]
                .religion
                .as_deref()
                .is_some_and(|theirs| theirs != religion);
        let founder = self
            .players
            .iter()
            .find(|player| player.alive && player.religion.as_deref() == Some(religion))
            .map(|player| player.id);
        if let Some(founder) = founder.filter(|_| desecrated) {
            let guests = self.emergency_guests(founder, "religious");
            self.call_emergency(
                "religious",
                founder,
                city,
                Some(religion.to_string()),
                guests,
            );
        }
    }

    /// What each of `cities` follows.
    pub(super) fn religions_of(&self, cities: &[u32]) -> Vec<(u32, Option<String>)> {
        cities
            .iter()
            .map(|city| {
                let followed = self.city_religion(&self.cities[city]);
                (*city, followed.map(str::to_string))
            })
            .collect()
    }

    /// Pressure moved in cities that followed what `before` says. The game counts a
    /// city's followers anew after every change of its Pressure and tells the world
    /// when its faith is another one (`0x32db3c`), whatever moved it: a Missionary, a
    /// fight between Apostles, a neighbor's cities.
    #[track_caller]
    pub(super) fn cities_turned(&mut self, before: &[(u32, Option<String>)]) {
        self.exp_flips(before, std::panic::Location::caller());
        self.wake_beliefs();
        self.award_conversion_era_score(before);
        self.answer_for_turned_holy_cities(before);
    }

    /// Call a Religious Emergency for every Holy City that follows another
    /// faith than it did `before`.
    fn answer_for_turned_holy_cities(&mut self, before: &[(u32, Option<String>)]) {
        for (city, was) in before {
            let owner = self.cities[city].owner;
            if self.players[owner].holy_city != Some(*city) {
                continue;
            }
            let now = self.city_religion(&self.cities[city]);
            if let Some(now) = now.filter(|now| was.as_deref() != Some(*now)) {
                let now = now.to_string();
                self.call_religious_emergency(*city, &now);
            }
        }
    }

    /// `EMERGENCY_TRIGGER_NUKE_USED`: "used a nuclear weapon on a city".
    pub(super) fn call_nuclear_emergency(&mut self, attacker: usize) {
        if let Some(capital) = self.cities.palace_city_id(attacker) {
            let guests = self.emergency_guests(attacker, "nuclear");
            self.call_emergency("nuclear", attacker, capital, None, guests);
        }
    }

    /// `EMERGENCY_TRIGGER_WAR_DECLARED`, if the two once had an Alliance of
    /// level 2 or more. Wars for a Defensive Pact, for an Emergency and for a
    /// city-state's protection do not count; the caller leaves them out.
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
            let guests = self.emergency_guests(declarer, "betrayal");
            self.call_emergency("betrayal", declarer, capital, None, guests);
        }
    }

    /// CPL's public exploit rules distinguish a Military Emergency from
    /// aid, including a Military Aid Request. A player may neither call
    /// the former nor support it if another controller has put it to a vote.
    pub(crate) fn ffa_must_oppose(&self, request: &EmergencyProposal) -> bool {
        self.duel_trades == Some(DuelTrades::CplFfa) && request.kind == "military"
    }

    /// The requests `pid` may put to a Special Session now, for
    /// [`SPECIAL_SESSION_FAVOR`] each. One for aid is its target's to call, a
    /// hostile one anybody's who is asked to join. A call opens the session at
    /// the turn's end. In live games calls are blocked from the last special
    /// session's result until 15 turns later (`WC_PROPOSAL_BLOCKER_CONGRESS_LOCKOUT`),
    /// and until then a request waits. As in the control mod, seats in
    /// [`Game::congress_host_joiners`] request only their own disaster aid.
    pub fn requests_open_to(&self, pid: usize) -> Vec<&EmergencyProposal> {
        if self.league_skips_special_session(pid) {
            return Vec::new();
        }
        let blocked = self.last_special_session > 0
            && self.turn + 1 < self.last_special_session + SPECIAL_SESSION_SPACING;
        if blocked || self.players[pid].diplomatic_favor + f64::EPSILON < SPECIAL_SESSION_FAVOR {
            return Vec::new();
        }
        self.pending_emergencies
            .iter()
            .filter(|request| {
                if self.ffa_must_oppose(request) {
                    return false;
                }
                if request.kind != "send_aid" && self.congress_host_joiners.contains(&pid) {
                    return false;
                }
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
        if self.ffa_must_oppose(proposal) && !oppose {
            return false;
        }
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

    /// Whether what called the Emergency still stands, asked until it begins
    /// (`LOC_NOTIFICATION_EMERGENCY_AVERTED_*`): the city taken is not back
    /// with who founded it or who lost it, and the city-state is still in the
    /// target's hands. A third civilization may hold the city of a Military
    /// Emergency. A city destroyed ends all but the last two, which are about
    /// no city yet.
    pub(super) fn emergency_still_stands(&self, proposal: &EmergencyProposal) -> bool {
        let city = self.cities.get(&proposal.city);
        match proposal.kind.as_str() {
            "religious" => city.is_some(),
            "military" => city.is_some_and(|city| {
                city.owner != proposal.original_owner && Some(city.owner) != proposal.taken_from
            }),
            "city_state" => city.is_some_and(|city| city.owner == proposal.target),
            _ => true,
        }
    }

    /// The city an Emergency is about once it begins: the target's Capital in
    /// a Nuclear or a Betrayal one, and in a Military one if a third
    /// civilization has the city by then.
    pub(super) fn emergency_goal(&self, proposal: &EmergencyProposal) -> u32 {
        let held = self
            .cities
            .get(&proposal.city)
            .is_some_and(|city| city.owner == proposal.target);
        let named = match proposal.kind.as_str() {
            "nuclear" | "betrayal" => false,
            "military" => held,
            _ => true,
        };
        if named {
            return proposal.city;
        }
        self.cities
            .palace_city_id(proposal.target)
            .unwrap_or(proposal.city)
    }

    /// Nobody calls another of this kind on `target` for `LockoutTime` turns
    /// from `since`: the turn it ended, or for one that never began (voted
    /// down, joined by nobody, called off) the turn it was asked for.
    pub(super) fn lock_out_emergency(
        &mut self,
        kind: &str,
        target: usize,
        since: u32,
        members: &BTreeSet<usize>,
    ) {
        let until = since + emergency_lockout(kind);
        if until <= self.turn {
            return;
        }
        self.competition_lockout_until
            .insert(emergency_lockout_key(kind, target), until);
        for member in members {
            let key = emergency_member_key(target, *member);
            let until = until.max(self.competition_lockout_until.get(&key).map_or(0, |t| *t));
            self.competition_lockout_until.insert(key, until);
        }
    }

    /// The target lost the city, whoever took it and whatever becomes of it.
    /// That decides the Emergencies about it, for good; they end with the turn.
    pub(super) fn note_emergency_goal(&mut self, city: u32, target: usize) {
        for emergency in &mut self.active_emergencies {
            if emergency.is_a_war() && emergency.city == city && emergency.target == target {
                emergency.turns_held = 1;
            }
        }
    }

    /// The Emergencies that are over at the start of this turn, and whether
    /// their members won. A Religious one counts the turn afterwards if its
    /// city is off the new faith (`EMERGENCY_TRIGGER_CITY_RELIGIOUS_TURN`).
    pub(super) fn settle_emergencies(&mut self) -> Vec<(u32, bool)> {
        let mut settled = Vec::new();
        for index in 0..self.active_emergencies.len() {
            let players = &self.players;
            self.active_emergencies[index]
                .members
                .retain(|member| players[*member].alive);
            let emergency = &self.active_emergencies[index];
            if let Some(members_won) = self.emergency_outcome(emergency) {
                settled.push((emergency.id, members_won));
                continue;
            }
            let freed = emergency.religion.as_deref().is_some_and(|religion| {
                self.city_religion(&self.cities[&emergency.city]) != Some(religion)
            });
            self.active_emergencies[index].turns_held += u32::from(freed);
        }
        settled
    }

    /// Who has won, once it is decided. The members do if the target is gone,
    /// or no longer has the city, or in a Religious one after 11 turns off the
    /// new faith of the 20 on Online (one more than half). The target does if
    /// no member is left, when the time is up, and in a Religious one as soon
    /// as too few turns are left. All 22 logged against our own seat fit: 14
    /// lost on turn 11, eight won on turn 12 to 14.
    fn emergency_outcome(&self, emergency: &Emergency) -> Option<bool> {
        if !self.players[emergency.target].alive {
            return Some(true);
        }
        if emergency.members.is_empty() {
            return Some(false);
        }
        let holder = self.cities.get(&emergency.city).map(|city| city.owner);
        let needed = if emergency.religion.is_some() {
            (emergency.ends - emergency.started) / 2 + 1
        } else {
            1
        };
        let lost_by_the_target = holder.is_none()
            || emergency.turns_held >= needed
            || (emergency.is_a_war() && holder != Some(emergency.target));
        let too_late = self.turn >= emergency.ends
            || (emergency.religion.is_some()
                && emergency.turns_held + emergency.ends + 1 < needed + self.turn);
        if lost_by_the_target {
            Some(true)
        } else {
            too_late.then_some(false)
        }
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
        let before = self.religions_of(&reached);
        for cid in reached {
            let city = self.cities.get_mut(&cid).unwrap();
            *city.pressure.entry(religion.to_string()).or_insert(0.0) += PRESSURE_BURST;
        }
        self.cities_turned(&before);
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
mod ffa_tests;
#[cfg(test)]
mod tests;
