//! Diplomacy actions: declaring war, making peace, denouncing, and deals.
//!
//! `start_war` and the declaration actions, with the casus belli a
//! declaration may use (`casus_belli_available`), the grievances a
//! city-state attack incurs, and the bilateral relations a war ends.
//! Peace (`do_make_peace`, `conclude_peace`) and denouncing. Deals: proposing,
//! accepting and rejecting, whether a deal is a gift, research-alliance
//! boosts, cancelling trade deals. And the turn's `process_diplomacy`, with
//! the carbon favor penalty.
//!
//! Moved verbatim out of the `impl Game` block in `game/actions.rs`
//! (2026-11-05). Methods the rest of the action layer calls are
//! `pub(super)`; methods the rest of `game` calls keep that reach as
//! `pub(in crate::game)`; public ones stay public. The code is otherwise
//! unchanged.

use super::*;

/// `ALLIANCE_LEVEL_TWO_XP` and `ALLIANCE_LEVEL_THREE_XP`, at Standard speed.
const ALLIANCE_LEVEL_TWO_XP: u32 = 320;
const ALLIANCE_LEVEL_THREE_XP: u32 = 960;

#[cfg(test)]
mod league_income_tests;
#[cfg(test)]
mod peace_terms_tests;

impl Action {
    /// Offer `player` peace on the terms the war has come to, nothing paid by either side.
    pub fn offer_peace(player: usize) -> Self {
        Self::ProposeDeal {
            player,
            give_gold: 0.0,
            give_gpt: 0.0,
            request_gold: 0.0,
            request_gpt: 0.0,
            open_borders: false,
            friendship: false,
            peace: true,
            alliance: None,
        }
    }
}

impl Game {
    pub(in crate::game) fn denounced_long_enough(&self, denouncer: usize, target: usize) -> bool {
        if !self.denounced_active(denouncer, target) {
            return false;
        }
        if let Some(since) = self.players[denouncer].denounced_since.get(&target) {
            return self.turn >= *since + self.standard_duration(5);
        }
        // A pre-state field save still contains the expiry.  A denunciation
        // lasts thirty standard-scaled turns, so a remaining twenty-five (or
        // fewer) is the faithful legacy reconstruction of the five-turn wait.
        self.players[denouncer]
            .denounced_until
            .get(&target)
            .is_some_and(|until| *until <= self.turn + self.standard_duration(25))
    }

    /// An alliance's points belong to the pair, whatever its type: seven
    /// logged ones reached level 2 within 11 turns of changing it.
    pub(in crate::game) fn alliance_points_key(partner: usize) -> String {
        format!("alliance_points:{partner}")
    }

    /// The level an alliance has at `points`. The shipped thresholds scale as
    /// costs do and count four for each point here
    /// (`ALLIANCE_POINTS_MULTIPLIER`): 40 and 120 points at Online.
    pub(in crate::game) fn alliance_level(&self, points: f64) -> i32 {
        let reached = |xp: u32| points * 4.0 >= f64::from(self.game_speed.scale_whole(xp));
        if reached(ALLIANCE_LEVEL_THREE_XP) {
            3
        } else if reached(ALLIANCE_LEVEL_TWO_XP) {
            2
        } else {
            1
        }
    }

    /// Declaring on a city-state has its own witnesses in Gathering Storm:
    /// the Suzerain receives 100 grievances, while every other major with an
    /// Envoy there receives 50. These are explicitly enumerated rather than
    /// relationship spillover, so a third party is charged once even when it
    /// is also friends with the Suzerain.
    pub(in crate::game) fn city_state_declaration_grievances(
        &mut self,
        city_state: usize,
        declarers: &[usize],
    ) {
        if !self
            .players
            .get(city_state)
            .is_some_and(|player| player.alive && player.is_city_state())
        {
            return;
        }
        let suzerain = self.suzerain_of(city_state);
        let witnesses: Vec<(usize, f64)> = self
            .players
            .iter()
            .filter(|player| player.alive && player.is_major())
            .filter_map(|player| {
                if Some(player.id) == suzerain {
                    Some((player.id, CITY_STATE_SUZERAIN_WAR_GRIEVANCES))
                } else if self.envoys_at(player.id, city_state) > 0 {
                    Some((player.id, CITY_STATE_ENVOY_WAR_GRIEVANCES))
                } else {
                    None
                }
            })
            .collect();
        for declarer in declarers {
            for (witness, amount) in &witnesses {
                if *witness != *declarer {
                    self.add_direct_grievances(*witness, *declarer, *amount);
                }
            }
        }
    }

    /// The turn a war between these two can first be settled, while it is
    /// still too young to end. Declaring war is a commitment in Civ VI: the
    /// shipped `DIPLOMACY_WAR_MIN_TURNS` keeps it from being undone the turn
    /// after it is made, which is what turned this AI's diplomacy into a
    /// stutter of one-turn wars nobody fought.
    pub fn peace_available_at(&self, a: usize, b: usize) -> Option<u32> {
        // Nothing settles the war a world plays out to its last civilization.
        if self.fight_to_the_last(a, b) {
            return Some(u32::MAX);
        }
        let (first, second) = self.war_sides(a, b)?;
        let war = self.wars.get(&pair(first, second))?;
        let earliest = (war.started + self.standard_duration(WAR_MIN_TURNS))
            .max(war.joint_war_until.unwrap_or(0));
        (self.turn < earliest).then_some(earliest)
    }

    /// The era a Colonial War compares: the later of a player's technology and
    /// civic eras. Comparing technologies alone misses readings on which a live
    /// host allowed the war (docs/FIDELITY.md, "Who may declare which war").
    /// A rival's comes from the public statistics, where its trees are hidden.
    pub(in crate::game) fn colonial_war_era(&self, pid: usize) -> usize {
        self.observed_public_empire_stats
            .get(&pid)
            .and_then(|stats| stats.tech_era)
            .unwrap_or_else(|| self.player_era(pid))
    }

    pub(in crate::game) fn government_tier(&self, pid: usize) -> Option<u8> {
        crate::rules::government_tier(self.players.get(pid)?.government.as_deref()?)
    }

    /// Whether `pid` may start what asks for government tier `tier`.
    /// `Expansion1_Buildings.xml` gives each Government Plaza building a
    /// `GovernmentTierRequirement`, and the live production menu follows it:
    /// over 150 games of 2026-12-12..22, a second- or third-tier building was
    /// offered in none of the 1,865 readings taken below its tier. The game's
    /// own test (`2ab530` in the installed library) looks at the government of
    /// this moment alone: one of a lower tier takes the offer away again, and
    /// under Anarchy there is none.
    pub(in crate::game) fn government_tier_reached(&self, pid: usize, tier: u8) -> bool {
        self.government_tier(pid).unwrap_or(0) >= tier
    }

    /// Whether two of `pid`'s cities have a city of `other`'s within ten tiles, the same
    /// one if need be (`DIPLOMACY_ADJACENT_EMPIRE_CITIES_REQUIRED` and `_RANGE`; `920ecc`
    /// in the installed library).
    pub(in crate::game) fn territorial_war_available(&self, pid: usize, other: usize) -> bool {
        let theirs = self.player_city_ids(other);
        let at = |cid: &u32| self.cities[cid].pos;
        let near = |mine: &&u32| {
            theirs
                .iter()
                .any(|city| self.wdist(at(mine), at(city)) <= 10)
        };
        self.player_city_ids(pid).iter().filter(near).count() >= 2
    }

    /// May `pid` declare a Formal War on `other` now?
    pub(crate) fn formal_war_open(&self, pid: usize, other: usize) -> bool {
        self.casus_belli_available(pid, other, "formal_war")
    }

    pub(in crate::game) fn casus_belli_available(
        &self,
        pid: usize,
        other: usize,
        casus_belli: &str,
    ) -> bool {
        let Some(profile) = casus_belli_profile(casus_belli) else {
            return false;
        };
        if pid == other
            || pid >= self.players.len()
            || other >= self.players.len()
            || !self.players[pid].alive
            || !self.players[other].alive
            || self.players[pid].is_minor
            || self.players[other].is_minor
            || self.players[pid].is_barbarian
            || self.players[other].is_barbarian
            || !self.has_met(pid, other)
        {
            return false;
        }
        // Surprise declarations and joint-war agreements have separate paths.
        if !matches!(profile.id, "surprise_war" | "joint_war") {
            if let Some(allowed) = self.host_war_type_permission(pid, other, profile.id) {
                return allowed;
            }
        }
        // Whoever has been denounced may answer with any of these at once; the
        // side that denounced waits `DenouncementTurnsRequired`, which is 5 in
        // every row but the Protectorate and Golden Age War's.
        let denounced = self.denounced_active(pid, other) || self.denounced_active(other, pid);
        let waited = self.denounced_active(other, pid) || self.denounced_long_enough(pid, other);
        match profile.id {
            "formal_war" => waited,
            "holy_war" => {
                self.players[pid]
                    .civics
                    .contains(&crate::name!("diplomatic_service"))
                    && waited
                    && self.players[other]
                        .religion
                        .as_deref()
                        .is_some_and(|religion| {
                            self.cities.values().any(|city| {
                                city.owner == pid && self.city_religion(city) == Some(religion)
                            })
                        })
            }
            "reconquest_war" => {
                self.players[pid]
                    .civics
                    .contains(&crate::name!("defensive_tactics"))
                    && waited
                    && self
                        .cities
                        .values()
                        .any(|city| city.owner == other && city.original_owner == pid)
            }
            "protectorate_war" => {
                self.players[pid]
                    .civics
                    .contains(&crate::name!("defensive_tactics"))
                    && denounced
                    && self.players.iter().any(|city_state| {
                        city_state.alive
                            && city_state.is_city_state()
                            && self.suzerain_of(city_state.id) == Some(pid)
                            && self.is_at_war(other, city_state.id)
                    })
            }
            "liberation_war" => {
                self.players[pid]
                    .civics
                    .contains(&self.liberation_war_civic(pid))
                    && waited
                    && self.cities.values().any(|city| {
                        city.owner == other
                            && city.original_owner != pid
                            && self
                                .players
                                .get(city.original_owner)
                                .is_some_and(|founder| {
                                    founder.alive
                                        && founder.is_major()
                                        && (self.are_friends(pid, founder.id)
                                            || self.are_allied(pid, founder.id))
                                })
                    })
            }
            "colonial_war" => {
                self.players[pid]
                    .civics
                    .contains(&crate::name!("nationalism"))
                    && waited
                    && self.colonial_war_era(pid) >= self.colonial_war_era(other).saturating_add(2)
            }
            "territorial_war" => {
                self.players[pid]
                    .civics
                    .contains(&self.territorial_war_civic(pid))
                    && waited
                    && self.territorial_war_available(pid, other)
            }
            "golden_age_war" => self.dedication_active(pid, "to_arms") && denounced,
            "retribution_war" => {
                self.players[pid]
                    .civics
                    .contains(&crate::name!("early_empire"))
                    && waited
                    && self.players[other]
                        .broken_promises_until
                        .get(&pid)
                        .is_some_and(|until| *until > self.turn)
            }
            "ideological_war" => {
                self.players[pid].civics.contains(&crate::name!("ideology"))
                    && waited
                    && self.government_tier(pid) == Some(3)
                    && self.government_tier(other) == Some(3)
                    && self.players[pid].government != self.players[other].government
            }
            // Joint Wars are negotiated through a partner proposal; accepting
            // an arbitrary direct casus action would skip that consent.
            "joint_war" | "surprise_war" => false,
            _ => false,
        }
    }

    pub(in crate::game) fn end_bilateral_relations_for_war(&mut self, first: usize, second: usize) {
        self.cancel_routes_with(first, second);
        self.cancel_trade_deals_with(first, second);
        self.players[first].open_borders_until.remove(&second);
        self.players[second].open_borders_until.remove(&first);
        self.players[first].friends_until.remove(&second);
        self.players[second].friends_until.remove(&first);
        self.players[first].alliances.remove(&second);
        self.players[second].alliances.remove(&first);
        self.players[first].diplomatic_missions.remove(&second);
        self.players[second].diplomatic_missions.remove(&first);
        self.players[first].promises.remove(&second);
        self.players[second].promises.remove(&first);
    }

    /// "When you or your ally are researching a tech that the other has
    /// completed, or are researching the same tech"
    /// (`LOC_ALLIANCE_LV3_RESEARCH_EFFECT_1`).
    pub(in crate::game) fn allies_share_a_study(&self, first: usize, second: usize) -> bool {
        let helps = |student: usize, teacher: usize| {
            let study = self.players[student].research.as_deref();
            let teacher = &self.players[teacher];
            study.is_some_and(|tech| {
                teacher.research.as_deref() == Some(tech)
                    || teacher.techs.contains(&Name::new(tech))
            })
        };
        helps(first, second) || helps(second, first)
    }

    /// Who else is at war with `attackers` once they declare on `defenders`:
    /// the defenders' allies, and those allies' teams.
    ///
    /// An Alliance is a Defensive Pact ("automatically form a Defensive Pact",
    /// `LOC_DIPLOACTION_ALLIANCE_DESCRIPTION`), and Gathering Storm has no
    /// other kind. The pact is one hop: the allies of an ally stay out, and so
    /// do the attackers' own.
    pub(crate) fn pact_allies(
        &self,
        attackers: &BTreeSet<usize>,
        defenders: &[usize],
    ) -> BTreeSet<usize> {
        defenders
            .iter()
            .flat_map(|defender| self.players[*defender].alliances.iter())
            .filter(|(_, alliance)| alliance.ends > self.turn)
            .flat_map(|(ally, _)| self.team_members(*ally))
            .filter(|ally| self.players[*ally].alive && !attackers.contains(ally))
            .filter(|ally| {
                attackers
                    .iter()
                    .any(|attacker| self.pact_front_opens(*attacker, *ally))
            })
            .collect()
    }

    /// Whether an ally of the side that was struck fights `attacker`. A treaty
    /// keeps the two apart, and so does a Declaration of Friendship: we stayed
    /// out of all five logged wars between an ally and a friend of ours.
    fn pact_front_opens(&self, attacker: usize, ally: usize) -> bool {
        self.peace_treaty_until(attacker, ally).is_none()
            && !self.are_friends(attacker, ally)
            && !self.are_allied(attacker, ally)
    }

    /// Whether a friendship or an alliance keeps `pid` from declaring war on
    /// `other`. A team goes to war as one, so a pact between any two of the two
    /// sides does: "Some member of your team is a friend or ally of a member of
    /// this player's team"
    /// (`LOC_DIPLOMACY_ACTION_FAILURE_REASON_FRIENDLY_TEAM_MEMBERS`).
    pub(crate) fn pact_bars_war(&self, pid: usize, other: usize) -> bool {
        let bound = |first: usize, second: usize| {
            self.are_friends(first, second) || self.are_allied(first, second)
        };
        if bound(pid, other) {
            return true;
        }
        if self.players[pid].team.is_none() && self.players[other].team.is_none() {
            return false;
        }
        let side = |of: usize| {
            self.players
                .iter()
                .filter(move |member| {
                    member.id == of || (member.alive && self.same_team(of, member.id))
                })
                .map(|member| member.id)
        };
        side(pid).any(|first| side(other).any(|second| bound(first, second)))
    }

    /// Why `pid` may not open a war on `other` by itself, whatever the casus belli.
    fn may_open_a_war(&self, pid: usize, other: usize) -> Result<(), String> {
        if other == pid || other >= self.players.len() || !self.players[other].alive {
            return Err("invalid war target".into());
        }
        if self.players[pid].is_barbarian || self.players[other].is_barbarian {
            return Err("barbarians are always at war".into());
        }
        if self.players[pid].is_minor {
            return Err("city-states do not declare war independently".into());
        }
        if !self.has_met(pid, other) {
            return Err("cannot declare war before contact".into());
        }
        if self.is_at_war(pid, other) {
            return Err("already at war".into());
        }
        if self.pact_bars_war(pid, other) {
            return Err("friendship and alliance declarations must expire before war".into());
        }
        if self.emergency_coalition_pair(pid, other) {
            return Err(
                "active Emergency coalition members cannot declare war on each other".into(),
            );
        }
        if let Some(until) = self.peace_treaty_until(pid, other) {
            return Err(format!("a peace treaty holds until turn {until}"));
        }
        Ok(())
    }

    /// Why `pid` may not declare a surprise war on `other` now. Asked before a nuclear
    /// strike, which declares it by going off.
    pub(in crate::game) fn may_open_a_surprise_war(
        &self,
        pid: usize,
        other: usize,
    ) -> Result<(), String> {
        if self.host_blocks_war(pid, other) {
            return Err("host forbids declaring war this turn".into());
        }
        if !self.surprise_war_allowed(pid, other) {
            return Err("no surprise war may be declared between these two".into());
        }
        self.may_open_a_war(pid, other)?;
        // A treaty of one team mate holds for the whole side, as in `start_war`.
        let sides = (self.team_members(pid), self.team_members(other));
        let treaty = sides.0.iter().any(|ours| {
            sides.1.iter().any(|theirs| {
                !self.same_team(*ours, *theirs)
                    && self.players[*ours].alive
                    && self.players[*theirs].alive
                    && self.peace_treaty_until(*ours, *theirs).is_some()
            })
        });
        if treaty {
            return Err("a peace treaty blocks one front of this war".into());
        }
        Ok(())
    }

    pub(in crate::game) fn start_war(
        &mut self,
        pid: usize,
        other: usize,
        profile: CasusBelliProfile,
        joint_partner: Option<usize>,
    ) -> Result<(), String> {
        self.may_open_a_war(pid, other)?;
        let mut declared_principals = vec![pid];
        if let Some(partner) = joint_partner {
            if profile.id != "joint_war"
                || partner == pid
                || partner == other
                || partner >= self.players.len()
                || !self.players[partner].alive
                || !self.players[partner].is_major()
                || !self.has_met(partner, other)
                || self.is_at_war(partner, other)
                || self.pact_bars_war(partner, other)
                || self.emergency_coalition_pair(partner, other)
                || self.peace_treaty_until(partner, other).is_some()
            {
                return Err("joint-war partner cannot declare against that target".into());
            }
            declared_principals.push(partner);
        }
        // Gathering Storm's `WORLD_CONGRESS_REQUEST_FOR_MILITARY_AID_GRIEVANCES_MIN`
        // tests the target's grievance ledger when a declarer begins the war.
        // Capture that pre-declaration state before the war's own grievance
        // accounting can make an ordinary declaration appear eligible.
        let military_aid_request = declared_principals.iter().any(|declarer| {
            self.players[other]
                .grievances
                .get(declarer)
                .is_some_and(|grievances| *grievances >= MILITARY_AID_REQUEST_GRIEVANCES_MIN)
        });
        let attackers: BTreeSet<usize> = declared_principals
            .iter()
            .flat_map(|principal| self.team_members(*principal))
            .filter(|member| self.players[*member].alive)
            .collect();
        if attackers.is_empty() {
            return Err("no living attacker".into());
        }
        let mut defenders: BTreeSet<usize> = self
            .team_members(other)
            .into_iter()
            .filter(|member| self.players[*member].alive)
            .collect();
        let initial_defenders: Vec<usize> = defenders.iter().copied().collect();
        defenders.extend(self.pact_allies(&attackers, &initial_defenders));
        // A treaty can reject the declaration against one of its actual
        // targets.  It must not, however, reject a legal primary declaration
        // merely because an ally of the target has a treaty with the attacker;
        // that ally simply stays out of the war below.
        for attacker in &attackers {
            for defender in &initial_defenders {
                if attacker != defender
                    && !self.same_team(*attacker, *defender)
                    && self.peace_treaty_until(*attacker, *defender).is_some()
                {
                    return Err("a peace treaty blocks one front of this war".into());
                }
            }
        }
        let answerable: Vec<usize> = declared_principals
            .iter()
            .copied()
            .filter(|declarer| !self.joins_an_allys_war(*declarer, other))
            .collect();
        for declarer in &answerable {
            let charged = self.war_profile_of(*declarer, profile);
            // `SHARE_WAR_GRIEVANCES_DEFENSIVE_PERCENT`, for a victim that holds
            // Grievances against the declarer.
            let amount = charged.declaration_grievances();
            self.add_war_grievances(other, *declarer, amount, |balance| balance >= 1.0);
        }
        if self.players[other].is_minor {
            self.city_state_declaration_grievances(other, &answerable);
        }
        // Eureka bookkeeping: Defensive Tactics wants a war declared on you,
        // Nationalism a war declared with a named justification.
        for defender in &defenders {
            bump(&mut self.players[*defender], "received_dow");
        }
        if profile.id != "surprise_war" {
            for declarer in &declared_principals {
                bump(&mut self.players[*declarer], "casus_belli");
            }
        }
        let (aggressor, defender) = (self.civ_name(pid), self.civ_name(other));
        let message = format!("{aggressor} declared war on {defender}");
        for participant in attackers.iter().copied().chain(defenders.iter().copied()) {
            self.note(participant, "War", message.clone(), None);
        }
        let conflict = self.allocate_conflict_id();
        let joint_war_until = (profile.id == "joint_war")
            .then(|| self.turn + self.standard_duration(STANDARD_DEAL_TURNS));
        // Whom another civilization declared war on: the target's side, and a
        // declarer whom the target's ally answers.
        let mut received = BTreeSet::new();
        for attacker in attackers {
            for defender in defenders.iter().copied() {
                if attacker == defender || self.same_team(attacker, defender) {
                    continue;
                }
                // An ally widens the declared war, but not against somebody it
                // has a treaty or a friendship with. The principal declaration
                // was checked above; every other pair needs its own test.
                if !initial_defenders.contains(&defender)
                    && !self.pact_front_opens(attacker, defender)
                {
                    continue;
                }
                let front = pair(attacker, defender);
                // Nobody learns who they are fighting from the battlefield.
                // A war widened by a pact introduces its new belligerents, so
                // an ally dragged in is on the ledger of everyone it now
                // fights whether or not it has seen them.
                self.record_contact(attacker, defender);
                let opened = self.at_war.insert(front);
                self.end_bilateral_relations_for_war(attacker, defender);
                if self.players[defender].is_minor {
                    self.set_envoys(attacker, defender, 0);
                }
                if opened {
                    received.insert(if initial_defenders.contains(&defender) {
                        defender
                    } else {
                        attacker
                    });
                    // Only the agreed signatories' fronts against the named
                    // target carry the Joint War's 30-turn commitment. A
                    // defensive-pact responder is a real belligerent, but it
                    // did not sign the joint-war deal and may make peace on
                    // the normal war timetable.
                    let committed_joint_war = joint_war_until.filter(|_| {
                        declared_principals.contains(&attacker)
                            && initial_defenders.contains(&defender)
                    });
                    self.open_war_front(
                        attacker,
                        defender,
                        WarDeclaration {
                            conflict,
                            declarer: pid,
                            target: other,
                            declared_front: attacker == pid && defender == other,
                            casus_belli: Some(profile.id.to_string()),
                            joint_war_until: committed_joint_war,
                        },
                    );
                }
            }
        }
        if !self.players[other].is_minor {
            for declarer in &declared_principals {
                self.leader_declared_war(*declarer, profile.id);
                if profile.id != "protectorate_war" {
                    self.call_betrayal_emergency(*declarer, other);
                }
            }
        }
        for player in received {
            self.leader_war_received(player);
        }
        self.recall_governors_from_enemies();
        self.sync_war_log();
        if military_aid_request {
            self.ask_for_aid(other, NativeCompetitionTrigger::WarWithGrievances);
        }
        Ok(())
    }

    /// Carry out an accepted Joint War on `target`. One who is fighting it
    /// already declares nothing new, but signs for the same 30 turns (`Duration`
    /// of both rows).
    fn agree_to_fight(&mut self, from: usize, to: usize, target: usize) -> Result<(), String> {
        let (declarer, partner, fighting) =
            match (self.is_at_war(from, target), self.is_at_war(to, target)) {
                (true, _) => (to, None, Some(from)),
                (_, true) => (from, None, Some(to)),
                _ => (from, Some(to), None),
            };
        let profile = casus_belli_profile("joint_war").unwrap();
        self.start_war(declarer, target, profile, partner)?;
        if let Some(fighting) = fighting {
            if let Some(seat) = self.ffa_decision_seat() {
                self.block_view_peace(seat, fighting, target);
            } else {
                let until = self.turn + self.standard_duration(STANDARD_DEAL_TURNS);
                if let Some(war) = self.wars.get_mut(&pair(fighting, target)) {
                    war.joint_war_until = Some(until);
                }
            }
        }
        Ok(())
    }

    pub(crate) fn host_blocks_war(&self, pid: usize, other: usize) -> bool {
        self.host_war_blocks.contains(&(pid, other, self.turn))
    }

    pub(crate) fn host_war_type_permission(
        &self,
        pid: usize,
        other: usize,
        casus_belli: &str,
    ) -> Option<bool> {
        let statement = native_war_statement(casus_belli)?;
        self.host_war_type_permissions
            .get(&(pid, other))
            .filter(|observed| observed.turn == self.turn)
            .map(|observed| {
                observed
                    .permissions
                    .get(statement)
                    .copied()
                    .unwrap_or(false)
            })
    }

    /// Whether `pid` may open a war on `other` without a casus belli, as far as
    /// their identities go. Canada declares none (`TRAIT_NO_SUPRISE_WAR_FOR_CANADA`),
    /// which shuts it out of war on city-states altogether, and no full
    /// civilization declares one on Canada (`TRAIT_NO_SUPRISE_WAR_ON_CANADA`).
    /// The host's own answer comes first where it gave one.
    pub(crate) fn surprise_war_allowed(&self, pid: usize, other: usize) -> bool {
        self.host_war_type_permission(pid, other, "surprise_war")
            .unwrap_or_else(|| {
                !self.owns_civ_unique(pid, "Canada")
                    && !(self.owns_civ_unique(other, "Canada") && self.players[pid].is_major())
            })
    }

    pub(in crate::game) fn do_declare_war(
        &mut self,
        pid: usize,
        other: usize,
    ) -> Result<(), String> {
        if self.host_blocks_war(pid, other) {
            return Err("host forbids declaring war this turn".into());
        }
        if !self.surprise_war_allowed(pid, other) {
            return Err("no surprise war may be declared between these two".into());
        }
        self.start_war(
            pid,
            other,
            casus_belli_profile("surprise_war").unwrap(),
            None,
        )
    }

    pub(in crate::game) fn do_declare_war_with_casus_belli(
        &mut self,
        pid: usize,
        other: usize,
        casus_belli: &str,
    ) -> Result<(), String> {
        if self.host_blocks_war(pid, other) {
            return Err("host forbids declaring war this turn".into());
        }
        let Some(profile) = casus_belli_profile(casus_belli) else {
            return Err("unknown casus belli".into());
        };
        if !self.casus_belli_available(pid, other, profile.id) {
            return Err("casus belli requirements are not met".into());
        }
        self.start_war(pid, other, profile, None)?;
        // A Formal War, a Surprise War and a Joint War have no cause to be told (`60c1c4`).
        if !matches!(profile.id, "formal_war" | "surprise_war" | "joint_war") {
            self.add_historic_moment(pid, "MOMENT_WAR_DECLARED_USING_CASUS_BELLI");
        }
        Ok(())
    }

    pub(in crate::game) fn do_denounce(&mut self, pid: usize, other: usize) -> Result<(), String> {
        if other == pid
            || other >= self.players.len()
            || !self.players[other].alive
            || !self.has_met(pid, other)
            || !self.players[other].is_major()
            || !self.players[pid].is_major()
            || self.is_at_war(pid, other)
            || self.are_friends(pid, other)
            || self.alliance_with(pid, other).is_some()
        {
            return Err("cannot denounce that player".into());
        }
        // `DiplomaticStateActions` offers `DIPLOACTION_DENOUNCE` to Friendly,
        // Neutral and Unfriendly leaders only, so nobody denounces back.
        if self.denounced_active(pid, other) || self.denounced_active(other, pid) {
            return Err("one of the two has already denounced the other".into());
        }
        let until = self.agreement_end();
        self.players[pid].denounced_until.insert(other, until);
        self.players[pid].denounced_since.insert(other, self.turn);
        self.add_direct_grievances(other, pid, 25.0);
        Ok(())
    }

    /// How long Gold per turn, a luxury and Open Borders run in a deal: 30
    /// turns at every game speed. `DiplomacyDealView.lua` writes the number
    /// into the item (`ms_DefaultMultiTurnGoldDuration = 30`, line 84;
    /// `pDealItem:SetDuration(30)`, line 1340) and nothing scales it. On Online
    /// a luxury that was sold comes back 30 turns later, not 20.
    pub(crate) fn diplomatic_deal_turns(&self) -> u32 {
        STANDARD_DEAL_TURNS
    }

    /// First turn on which a denouncement, a Declared Friendship or an Alliance
    /// signed now no longer stands. `DIPLOMACY_DENOUNCE_TIME_LIMIT` and its
    /// like (30, scaled) are the last age at which it still does: a friendship
    /// shows 0 turns left on that turn (`DiplomacyActionView.lua:1511`).
    pub(crate) fn agreement_end(&self) -> u32 {
        self.turn + self.standard_duration(30) + 1
    }

    /// Net positive Gold per turn `pid` can commit to a new recurring deal
    /// without going negative, accounting for recurring contracts signed
    /// earlier on this same turn (prior-turn contracts are already included in
    /// `players[pid].gold_per_turn` by `settle_gold_budget`).
    pub(crate) fn available_deal_gpt(&self, pid: usize) -> f64 {
        self.uncommitted_income(pid).max(0.0)
    }

    /// Keep the sign for recipients. Settled income already counts older
    /// contracts. Only add the net amount agreed since that settlement.
    fn uncommitted_income(&self, pid: usize) -> f64 {
        let Some(player) = self.players.get(pid) else {
            return 0.0;
        };
        player.gold_per_turn
            + self.net_deal_gold(pid, |deal| {
                deal.started == self.turn && deal.ends > self.turn
            })
    }

    /// Premier League Season 6, Negative gold-per-turn. The payer's
    /// affordability check alone would allow a recipient to stay in
    /// deficit. A corrective payment must cover the full shortfall.
    pub(in crate::game) fn league_income_fits(
        &self,
        from: usize,
        to: usize,
        give: f64,
        request: f64,
    ) -> bool {
        let fits = |recipient, amount| {
            amount == 0.0
                || !self.check_league_market(recipient)
                || self.uncommitted_income(recipient) + amount >= -1e-9
        };
        fits(to, give) && fits(from, request)
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::game) fn do_propose_deal(
        &mut self,
        pid: usize,
        other: usize,
        give_gold: f64,
        give_gpt: f64,
        request_gold: f64,
        request_gpt: f64,
        open_borders: bool,
        friendship: bool,
        peace: bool,
        alliance: Option<&str>,
    ) -> Result<(), String> {
        // The host sends a typed Alliance alone (DiplomacyActionView_Expansion1.lua:
        // 140-217). Remove the model's bundled passage request on that path.
        // A separate Open Borders proposal still needs its own permission.
        let open_borders =
            open_borders && !(alliance.is_some() && self.host_alliances(pid, other).is_some());
        if other == pid
            || other >= self.players.len()
            || !self.players[other].alive
            || !self.has_met(pid, other)
            || self.players[other].is_minor
            || self.players[other].is_barbarian
            || self.players[pid].is_minor
            || self.players[pid].is_barbarian
            || !give_gold.is_finite()
            || self.duel_bars_payment([give_gold, give_gpt, request_gold, request_gpt])
            || !give_gpt.is_finite()
            || !request_gold.is_finite()
            || !request_gpt.is_finite()
            || give_gold < 0.0
            || give_gpt < 0.0
            || request_gold < 0.0
            || request_gpt < 0.0
            || (give_gpt > 0.0 && request_gpt > 0.0)
            || !self.league_income_fits(pid, other, give_gpt, request_gpt)
            || give_gold > self.players[pid].gold
            || (give_gpt > 0.0 && give_gpt > self.available_deal_gpt(pid) + 1e-9)
            || request_gold > self.players[other].gold
            || (request_gpt > 0.0 && request_gpt > self.available_deal_gpt(other) + 1e-9)
            || (peace && self.peace_is_open(pid, other).is_err())
            || ((friendship
                || open_borders
                || alliance.is_some()
                || ((give_gpt > 0.0 || request_gpt > 0.0) && !peace))
                && self.is_at_war(pid, other))
            || (open_borders && !self.can_open_borders(pid, other))
            || (alliance.is_some() && !self.pacts_open(pid, other))
            || (alliance.is_some() && self.exp_one_friend_bars(pid, other))
            || (friendship && !self.friendship_open(pid, other))
        {
            return Err("invalid diplomatic deal".into());
        }
        if let Some(kind) = alliance {
            if !matches!(
                kind,
                "research" | "cultural" | "economic" | "military" | "religious"
            ) || !(friendship || self.are_friends(pid, other))
                || !self.can_ally(pid, other)
                || self.alliance_with(pid, other).is_some()
                || self.alliance_kind_taken(pid, pid, kind)
                || self.alliance_kind_taken(pid, other, kind)
            {
                return Err("alliance is unavailable".into());
            }
        }
        // A proposal that only gives Gold is a gift (legal, and priced at
        // nothing here — see `validate_trade`); one that only asks is a demand
        // and goes through `Action::DemandGold`; an exchange goes through the trade
        // lane, where both sides must gain.
        let gift = (give_gold > 0.0 || give_gpt > 0.0) && request_gold <= 0.0 && request_gpt <= 0.0;
        if !open_borders && !friendship && !peace && alliance.is_none() && !gift {
            return Err("economic exchanges must use mutually favorable trade terms".into());
        }
        let id = self.next_deal_id;
        self.next_deal_id = self.next_deal_id.saturating_add(1);
        self.pending_deals.push(DiplomaticDeal {
            id,
            from: pid,
            to: other,
            give_gold,
            give_gpt,
            request_gold,
            request_gpt,
            open_borders,
            friendship,
            peace,
            alliance: alliance.map(str::to_string),
            joint_war_target: None,
            promise: None,
            demand: false,
            trade: None,
            expires: self.turn + self.standard_duration(10),
        });
        Ok(())
    }

    /// Whether the war between the two may be settled today.
    pub(in crate::game) fn peace_is_open(&self, pid: usize, other: usize) -> Result<(), String> {
        if self.emergency_bars_peace(pid, other) {
            return Err("active Emergency members cannot make peace with its target".into());
        }
        if !self.is_at_war(pid, other) {
            return Err("that war is already over".into());
        }
        self.check_peace_timing(pid, other)
    }

    fn check_peace_timing(&self, pid: usize, other: usize) -> Result<(), String> {
        if self.view_blocks_peace(pid, other) {
            return Err("this war cannot be settled this turn".into());
        }
        match self.peace_available_at(pid, other) {
            Some(until) => Err(format!("this war cannot be settled before turn {until}")),
            None => Ok(()),
        }
    }

    /// Why peace between the two cannot be had on these terms, if it cannot. A peace may
    /// hold whatever a trade may but Open Borders, one side may pay for all of it, and a
    /// damaged city goes too (`41f05c`).
    fn peace_terms_hold(
        &self,
        from: usize,
        to: usize,
        offer: &DealItems,
        request: &DealItems,
    ) -> Result<(), String> {
        self.peace_is_open(from, to)?;
        self.check_league_terms(from, offer, request)?;
        if offer.open_borders || request.open_borders {
            return Err("Open Borders are not for a civilization at war".into());
        }
        self.goods_can_change_hands(from, to, offer, request)
    }

    /// `Action::PeaceTerms`: peace for goods or cities, which the other side has to accept.
    pub(in crate::game) fn do_offer_peace_terms(
        &mut self,
        pid: usize,
        other: usize,
        offer: &DealItems,
        request: &DealItems,
    ) -> Result<(), String> {
        self.peace_terms_hold(pid, other, offer, request)?;
        let terms = TradeTerms {
            offer: offer.clone(),
            request: request.clone(),
            mission: None,
        };
        self.put_to_a_person(pid, other, terms);
        self.pending_deals.last_mut().unwrap().peace = true;
        Ok(())
    }

    /// The offers of peace that hand one city back: each that either side took from the
    /// other in this war and still occupies.
    pub(in crate::game) fn peaces_that_return_a_city(
        &self,
        pid: usize,
        other: usize,
    ) -> Vec<Action> {
        let offers = self.cities.values().filter_map(|city| {
            let city_alone = Box::new(DealItems {
                cities: vec![city.id],
                ..DealItems::default()
            });
            let (offer, request) = match (city.owner, city.occupied_from?) {
                sides if sides == (pid, other) => (city_alone, Box::default()),
                sides if sides == (other, pid) => (Box::default(), city_alone),
                _ => return None,
            };
            self.peace_terms_hold(pid, other, &offer, &request).ok()?;
            Some(Action::PeaceTerms {
                player: other,
                offer,
                request,
            })
        });
        offers.collect()
    }

    /// What `giver` hands over with a peace, in the words of the war's ledger.
    fn words_of_the_goods(&self, giver: usize, receiver: usize, items: &DealItems) -> Vec<String> {
        let (from, to) = (self.civ_name(giver), self.civ_name(receiver));
        let gold = [
            (items.gold, String::new()),
            (
                items.gold_per_turn,
                format!("/turn for {} turns", self.diplomatic_deal_turns()),
            ),
        ];
        let mut words: Vec<String> = gold
            .iter()
            .filter(|(amount, _)| *amount > 0.0)
            .map(|(amount, how)| format!("{from} paid {} Gold{how} to {to}", amount.round() as i64))
            .collect();
        if items.diplomatic_favor > 0.0 {
            let favor = items.diplomatic_favor.round() as i64;
            words.push(format!("{from} gave {favor} Diplomatic Favor to {to}"));
        }
        for (what, amount) in items.resources.iter().chain(&items.great_works) {
            words.push(format!("{from} gave {amount} {} to {to}", pretty(what)));
        }
        if !items.captured_spies.is_empty() {
            let spies = items.captured_spies.len();
            words.push(format!("{from} released {spies} of {to}'s Spies"));
        }
        for city in items.cities.iter().filter_map(|city| self.cities.get(city)) {
            let returned = city.occupied_from == Some(receiver);
            let how = if returned { "returned" } else { "ceded" };
            words.push(format!("{from} {how} {} to {to}", city.name));
        }
        words
    }

    /// Put a trade to a person, who answers it with the other proposals. One waits at a time.
    pub(in crate::game) fn offer_trade(
        &mut self,
        from: usize,
        to: usize,
        offer: &DealItems,
        request: &DealItems,
    ) -> Result<(), String> {
        if self.waits_for_an_answer(from, to, false) {
            return Err("they have not answered your last trade".into());
        }
        let terms = TradeTerms {
            offer: offer.clone(),
            request: request.clone(),
            mission: None,
        };
        self.put_to_a_person(from, to, terms);
        Ok(())
    }

    /// Ask a person to receive a Delegation or an Embassy that brings them `price` Gold.
    pub(in crate::game) fn offer_mission(
        &mut self,
        from: usize,
        to: usize,
        kind: &str,
        price: f64,
    ) {
        let offer = DealItems {
            gold: price,
            ..DealItems::default()
        };
        let terms = TradeTerms {
            offer,
            request: DealItems::default(),
            mission: Some(kind.to_string()),
        };
        self.put_to_a_person(from, to, terms);
    }

    /// Whether a trade of `from`, or a mission of theirs, still waits for the answer of `to`.
    pub(in crate::game) fn waits_for_an_answer(
        &self,
        from: usize,
        to: usize,
        mission: bool,
    ) -> bool {
        self.pending_deals.iter().any(|deal| {
            (deal.from, deal.to) == (from, to)
                && deal.expires >= self.turn
                && (deal.trade.as_deref()).is_some_and(|terms| terms.mission.is_some() == mission)
        })
    }

    fn put_to_a_person(&mut self, from: usize, to: usize, terms: TradeTerms) {
        let id = self.next_deal_id;
        self.next_deal_id = self.next_deal_id.saturating_add(1);
        self.pending_deals.push(DiplomaticDeal {
            id,
            from,
            to,
            give_gold: 0.0,
            give_gpt: 0.0,
            request_gold: 0.0,
            request_gpt: 0.0,
            open_borders: false,
            friendship: false,
            peace: false,
            alliance: None,
            joint_war_target: None,
            promise: None,
            demand: false,
            trade: Some(Box::new(terms)),
            expires: self.turn + self.standard_duration(10),
        });
    }

    /// Whether a trade put to `deal.to` can still be made and the one who proposed it, if a
    /// computer player, still gains by it. What it is worth to `deal.to` is for them to say.
    fn trade_still_stands(&self, deal: &DiplomaticDeal, terms: &TradeTerms) -> Result<(), String> {
        if let Some(kind) = terms.mission.as_deref() {
            return self.mission_price(deal.from, deal.to, kind).map(|_| ());
        }
        let TradeTerms { offer, request, .. } = terms;
        // The other party may have sent the proposal outside league planning.
        self.check_league_terms(deal.to, offer, request)?;
        if deal.peace {
            return self.peace_terms_hold(deal.from, deal.to, offer, request);
        }
        self.trade_can_be_carried_out(deal.from, deal.to, offer, request)?;
        let gains = |utilities: (f64, f64)| request.is_empty() || utilities.0 > 0.25;
        if !self.is_human_seat(deal.from)
            && !gains(self.trade_utilities(deal.from, deal.to, offer, request))
        {
            return Err("they no longer want this trade".into());
        }
        Ok(())
    }

    /// What the goods put to `deal.to` in a trade, or with a peace, are worth to them; `None`
    /// for any other proposal.
    pub fn trade_offer_worth(&self, deal: &DiplomaticDeal) -> Option<f64> {
        let TradeTerms { offer, request, .. } = deal.trade.as_deref()?;
        let worth = self.trade_utilities(deal.from, deal.to, offer, request);
        Some(worth.1)
    }

    /// Whether the alliance `deal` offers, if any, can still be signed: a player
    /// has one of each kind at a time, and two players one between them
    /// (`GetAllianceType` answers with a single kind).
    pub(in crate::game) fn alliance_still_open(&self, deal: &DiplomaticDeal) -> bool {
        deal.alliance.as_deref().is_none_or(|kind| {
            self.alliance_with(deal.from, deal.to).is_none()
                && [deal.from, deal.to]
                    .into_iter()
                    .all(|side| !self.alliance_kind_taken(deal.to, side, kind))
        })
    }

    /// Why `deal` cannot be accepted as things stand, if it cannot. The menu asks
    /// this too, so that an offer whose terms have died is not still on it.
    pub(in crate::game) fn deal_still_stands(&self, deal: &DiplomaticDeal) -> Result<(), String> {
        if deal.expires < self.turn
            || !deal.give_gold.is_finite()
            || self.duel_bars_payment([
                deal.give_gold,
                deal.give_gpt,
                deal.request_gold,
                deal.request_gpt,
            ])
            || !deal.give_gpt.is_finite()
            || !deal.request_gold.is_finite()
            || !deal.request_gpt.is_finite()
            || deal.give_gold < 0.0
            || deal.give_gpt < 0.0
            || deal.request_gold < 0.0
            || deal.request_gpt < 0.0
            || (deal.give_gpt > 0.0 && deal.request_gpt > 0.0)
            || !self.league_income_fits(deal.from, deal.to, deal.give_gpt, deal.request_gpt)
            || self.players[deal.from].gold < deal.give_gold
            || (deal.give_gpt > 0.0 && deal.give_gpt > self.available_deal_gpt(deal.from) + 1e-9)
            || self.players[deal.to].gold < deal.request_gold
            || (deal.request_gpt > 0.0
                && deal.request_gpt > self.available_deal_gpt(deal.to) + 1e-9)
        {
            return Err("deal can no longer be fulfilled".into());
        }
        if let Some(terms) = deal.trade.as_deref() {
            return self.trade_still_stands(deal, terms);
        }
        let special_count = deal.joint_war_target.is_some() as u8
            + deal.promise.is_some() as u8
            + deal.demand as u8;
        if special_count > 1 {
            return Err("diplomatic proposal combines incompatible requests".into());
        }
        if let Some(target) = deal.joint_war_target {
            if !self.joint_war_available(deal.from, deal.to, target) {
                return Err("a Joint War is no longer available".into());
            }
        }
        if let Some(promise) = deal.promise.as_deref() {
            if !Self::valid_promise_kind(promise)
                || !self.major_diplomatic_counterpart(deal.from, deal.to)
                || self.is_at_war(deal.from, deal.to)
                || !self.promise_request_incident_exists(deal.from, deal.to, promise)
            {
                return Err("that diplomatic promise is no longer available".into());
            }
        }
        if deal.demand && !self.demand_available(deal.from, deal.to) {
            return Err("that demand is no longer available".into());
        }
        // An offer outlives the war it was written for. The sides can settle,
        // watch the treaty lapse and open a second war while the first offer
        // is still pending, so the peace clause has to answer for the war
        // actually being fought. Proposing already refuses both of these; an
        // acceptance that did not re-check them signed away a war on the turn
        // it was declared, and the ledger read as a dozen one-turn wars.
        if deal.peace {
            self.peace_is_open(deal.from, deal.to)?;
        }
        // Two offers of one kind can be waiting at once. The first one signed
        // closes the other: "You already have an Alliance of this type with
        // another civilization."
        if !self.alliance_still_open(deal) {
            return Err("an alliance already in force leaves no room for this one".into());
        }
        let binds = deal.friendship || deal.alliance.is_some();
        if binds && self.exp_one_friend_bars(deal.from, deal.to) {
            return Err("one of the two has a friend already".into());
        }
        Ok(())
    }

    pub(in crate::game) fn do_accept_deal(
        &mut self,
        pid: usize,
        deal_id: u32,
    ) -> Result<(), String> {
        let index = self
            .pending_deals
            .iter()
            .position(|deal| deal.id == deal_id && deal.to == pid)
            .ok_or_else(|| "no such incoming deal".to_string())?;
        // Clone first and validate the live state before removing an offer.
        // An expired or stale agreement remains rejectable; accepting it must
        // not make it vanish simply because a precondition changed.
        let deal = self.pending_deals[index].clone();
        self.deal_still_stands(&deal)?;
        self.pending_deals.remove(index);
        if let Some(terms) = deal.trade.as_deref() {
            let TradeTerms { offer, request, .. } = terms;
            if deal.peace {
                // The cities go first: the peace cedes those still occupied when it is signed.
                let mut words = self.words_of_the_goods(deal.from, deal.to, offer);
                words.extend(self.words_of_the_goods(deal.to, deal.from, request));
                self.hand_over_goods(deal.from, deal.to, offer, request);
                self.conclude_peace(deal.from, deal.to, words);
                return Ok(());
            }
            match terms.mission.as_deref() {
                Some(kind) => self.open_mission(deal.from, deal.to, kind, offer.gold),
                None => self.carry_out_trade(deal.from, deal.to, offer, request),
            }
            return Ok(());
        }
        let mut peace_terms = Vec::new();
        if deal.give_gold > 0.0 {
            peace_terms.push(format!(
                "{} paid {} Gold to {}",
                self.civ_name(deal.from),
                deal.give_gold.round() as i64,
                self.civ_name(deal.to)
            ));
        }
        if deal.give_gpt > 0.0 {
            peace_terms.push(format!(
                "{} paid {} Gold/turn for {} turns to {}",
                self.civ_name(deal.from),
                deal.give_gpt.round() as i64,
                self.diplomatic_deal_turns(),
                self.civ_name(deal.to)
            ));
        }
        if deal.request_gold > 0.0 {
            peace_terms.push(format!(
                "{} paid {} Gold to {}",
                self.civ_name(deal.to),
                deal.request_gold.round() as i64,
                self.civ_name(deal.from)
            ));
        }
        if deal.request_gpt > 0.0 {
            peace_terms.push(format!(
                "{} paid {} Gold/turn for {} turns to {}",
                self.civ_name(deal.to),
                deal.request_gpt.round() as i64,
                self.diplomatic_deal_turns(),
                self.civ_name(deal.from)
            ));
        }
        if deal.open_borders {
            peace_terms.push(format!(
                "{} granted Open Borders to {}",
                self.civ_name(deal.from),
                self.civ_name(deal.to)
            ));
        }
        if deal.friendship {
            peace_terms.push("Declaration of Friendship".to_string());
        }
        if let Some(alliance) = deal.alliance.as_deref() {
            peace_terms.push(format!("{} Alliance", pretty(alliance)));
        }
        self.players[deal.from].gold += deal.request_gold - deal.give_gold;
        self.players[deal.to].gold += deal.give_gold - deal.request_gold;
        if deal.give_gpt > 0.0 || deal.request_gpt > 0.0 {
            // As in a trade, the instalments run through `active_trade_deals`
            // from next turn, so a declaration of war
            // (`cancel_trade_deals_with`) and an elimination end them.
            let id = self.next_deal_id;
            self.next_deal_id = self.next_deal_id.saturating_add(1);
            self.active_trade_deals.push(ActiveTradeDeal {
                id,
                from: deal.from,
                to: deal.to,
                offer: DealItems {
                    gold_per_turn: deal.give_gpt,
                    ..DealItems::default()
                },
                request: DealItems {
                    gold_per_turn: deal.request_gpt,
                    ..DealItems::default()
                },
                started: self.turn,
                ends: self.turn + self.diplomatic_deal_turns(),
            });
        }
        if Self::diplomatic_deal_is_gift(&deal) {
            self.record_gift(deal.from, deal.to);
            self.score_aid_gift(deal.from, deal.to, deal.give_gold);
        }
        if deal.peace {
            self.conclude_peace(deal.from, deal.to, peace_terms);
        }
        if deal.open_borders {
            let until = self.turn + self.diplomatic_deal_turns();
            self.players[deal.from]
                .open_borders_until
                .insert(deal.to, until);
        }
        if deal.friendship || deal.alliance.is_some() {
            let until = self.agreement_end();
            self.players[deal.from].friends_until.insert(deal.to, until);
            self.players[deal.to].friends_until.insert(deal.from, until);
        }
        if let Some(kind) = deal.alliance {
            let from_key = Self::alliance_points_key(deal.to);
            let to_key = Self::alliance_points_key(deal.from);
            let stored_quarter_points = self.players[deal.from]
                .counters
                .get(&from_key)
                .copied()
                .unwrap_or(0)
                .max(
                    self.players[deal.to]
                        .counters
                        .get(&to_key)
                        .copied()
                        .unwrap_or(0),
                );
            let points = stored_quarter_points as f64 / 4.0;
            let state = AllianceState {
                kind,
                points,
                level: self.alliance_level(points),
                ends: self.agreement_end(),
            };
            self.players[deal.from]
                .alliances
                .insert(deal.to, state.clone());
            self.players[deal.to].alliances.insert(deal.from, state);
            self.allied_spies_leave(deal.from, deal.to);
        }
        if let Some(target) = deal.joint_war_target {
            self.agree_to_fight(deal.from, deal.to, target)?;
        }
        if let Some(promise) = deal.promise {
            let until = self.turn + PROMISE_TURNS;
            self.players[deal.to]
                .promises
                .entry(deal.from)
                .or_default()
                .insert(promise.clone(), until);
            self.set_promise_refused_until(deal.to, deal.from, &promise, 0);
            let message = format!(
                "{} promised {} to {}",
                self.civ_name(deal.to),
                pretty(&promise),
                self.civ_name(deal.from)
            );
            self.note(deal.from, "Diplomacy", message.clone(), None);
            self.note(deal.to, "Diplomacy", message, None);
        }
        if deal.demand {
            let message = format!(
                "{} met {}'s Gold demand",
                self.civ_name(deal.to),
                self.civ_name(deal.from)
            );
            self.note(deal.from, "Diplomacy", message.clone(), None);
            self.note(deal.to, "Diplomacy", message, None);
        }
        Ok(())
    }

    pub(in crate::game) fn do_reject_deal(
        &mut self,
        pid: usize,
        deal_id: u32,
    ) -> Result<(), String> {
        let index = self
            .pending_deals
            .iter()
            .position(|deal| deal.id == deal_id && deal.to == pid)
            .ok_or_else(|| "no such incoming deal".to_string())?;
        let deal = self.pending_deals.remove(index);
        if let Some(promise) = deal.promise.as_deref() {
            self.refuse_promise(pid, deal.from, promise);
        } else if deal.demand {
            // No row prices this, and the Grievance log has no line for it.
            let message = format!(
                "{} refused {}'s demand",
                self.civ_name(pid),
                self.civ_name(deal.from)
            );
            self.note(deal.from, "Diplomacy", message.clone(), None);
            self.note(pid, "Diplomacy", message, None);
        } else if let Some(kind) = deal
            .trade
            .as_ref()
            .and_then(|terms| terms.mission.as_deref())
        {
            let message = format!(
                "{} turned away {}'s {}",
                self.civ_name(pid),
                self.civ_name(deal.from),
                Self::mission_name(kind)
            );
            self.note(deal.from, "Diplomacy", message.clone(), None);
            self.note(pid, "Diplomacy", message, None);
        }
        Ok(())
    }

    /// Say no to a promise, or let the question lie: "If you ignore or deny a
    /// Request from another civilization, the other civilization gets
    /// Grievances against you." The Favor goes back to the one who asked.
    fn refuse_promise(&mut self, promisor: usize, requester: usize, promise: &str) {
        self.players[requester].diplomatic_favor += PROMISE_REQUEST_FAVOR;
        let until = self.turn + PROMISE_TURNS;
        self.set_promise_refused_until(promisor, requester, promise, until);
        self.add_direct_grievances(requester, promisor, PROMISE_REFUSED_GRIEVANCES);
        let message = format!(
            "{} refused {}'s promise request",
            self.civ_name(promisor),
            self.civ_name(requester)
        );
        self.note(requester, "Diplomacy", message.clone(), None);
        self.note(promisor, "Diplomacy", message, None);
    }

    fn set_promise_refused_until(
        &mut self,
        promisor: usize,
        requester: usize,
        promise: &str,
        until: u32,
    ) {
        if let Some(incident) = self.players[requester]
            .diplomatic_incidents
            .get_mut(&promisor)
            .and_then(|incidents| incidents.get_mut(promise))
        {
            incident.refused_until = until;
        }
    }

    /// A diplomatic deal that only hands over Gold: legal as a gift, worth
    /// nothing to the relationship, counted on the ledger.
    pub(in crate::game) fn diplomatic_deal_is_gift(deal: &DiplomaticDeal) -> bool {
        (deal.give_gold > 0.0 || deal.give_gpt > 0.0)
            && deal.trade.is_none()
            && deal.request_gold <= 0.0
            && deal.request_gpt <= 0.0
            && !deal.open_borders
            && !deal.friendship
            && !deal.peace
            && deal.alliance.is_none()
            && deal.joint_war_target.is_none()
            && deal.promise.is_none()
            && !deal.demand
    }

    /// Favor a turn the grievances held against `pid` cost, less those `pid`
    /// holds against other civilizations: nothing up to 200, then 1 for each 50
    /// more, at most 10 (`FAVOR_GRIEVANCES_START`, `_DIVISOR` and `_MINIMUM` of
    /// `GlobalParameters`). The live host's "Excess Grievances Penalty" reads 6
    /// at 540, 10 at 781, and none at 561 held against us with 343 of our own.
    pub(in crate::game) fn grievance_favor_penalty(&self, pid: usize) -> f64 {
        let held = self
            .players
            .iter()
            .filter(|observer| observer.id != pid)
            .map(|observer| observer.grievances.get(&pid).copied().unwrap_or(0.0))
            .sum::<f64>();
        let owed = self.players[pid]
            .grievances
            .iter()
            .filter(|(offender, _)| {
                self.players
                    .get(**offender)
                    .is_some_and(|player| player.is_major())
            })
            .map(|(_, amount)| *amount)
            .sum::<f64>();
        let most = -self.rules.parameters.favor_grievances_minimum;
        ((held - owed - 200.0) / 50.0)
            .floor()
            .clamp(0.0, most.max(0.0))
    }

    /// Favor a turn `pid`'s Diplomatic Quarter earns: 1 for each foreign
    /// Delegation or Embassy it hosts (`DIPLOMATIC_QUARTER_DELEGATION_FAVOR`,
    /// `DIPLOMATIC_QUARTER_EMBASSY_FAVOR`). The live host lists the same
    /// amounts as "from Embassies" and "from Delegations".
    pub(in crate::game) fn foreign_mission_favor(&self, pid: usize) -> f64 {
        let quarter = crate::name!("diplomatic_quarter");
        let per_mission = self.rules.districts.get(quarter).map_or(0.0, |spec| {
            let effect = spec.effects.get("diplomatic_favor_per_foreign_mission");
            effect.copied().unwrap_or(0.0)
        });
        if per_mission == 0.0
            || !self.cities.values().any(|city| {
                city.owner == pid && self.city_has_active_district_family(city, quarter)
            })
        {
            return 0.0;
        }
        let missions = self
            .players
            .iter()
            .filter(|sender| sender.id != pid && sender.alive)
            .filter(|sender| sender.diplomatic_missions.contains_key(&pid))
            .count();
        per_mission * missions as f64
    }

    pub(in crate::game) fn process_diplomacy(&mut self, pid: usize) {
        let turn = self.turn;
        self.decay_war_weariness(pid);
        let ignored: Vec<(usize, usize, String)> = self
            .pending_deals
            .iter()
            .filter(|deal| deal.expires < turn)
            .filter_map(|deal| Some((deal.to, deal.from, deal.promise.clone()?)))
            .collect();
        self.pending_deals.retain(|deal| deal.expires >= turn);
        for (promisor, requester, promise) in ignored {
            self.refuse_promise(promisor, requester, &promise);
        }
        self.players[pid]
            .denounced_until
            .retain(|_, until| *until > turn);
        let active_denouncements: BTreeSet<usize> =
            self.players[pid].denounced_until.keys().copied().collect();
        self.players[pid]
            .denounced_since
            .retain(|other, _| active_denouncements.contains(other));
        self.players[pid]
            .friends_until
            .retain(|_, until| *until > turn);
        self.players[pid]
            .open_borders_until
            .retain(|_, until| *until > turn);
        self.players[pid]
            .alliances
            .retain(|_, alliance| alliance.ends > turn);
        for promises in self.players[pid].promises.values_mut() {
            promises.retain(|_, until| *until > turn);
        }
        self.players[pid]
            .promises
            .retain(|_, promises| !promises.is_empty());
        self.players[pid]
            .broken_promises_until
            .retain(|_, until| *until > turn);
        let offenders: Vec<usize> = self.players[pid].grievances.keys().copied().collect();
        for offender in offenders {
            if self.is_at_war(pid, offender) {
                continue;
            }
            // Cyber Warfare's DISABLE_GRIEVANCE_DECAY: what others hold
            // against its bearer never wears off.
            if self.policy_effect(offender, crate::name!("no_grievance_decay")) > 0.0 {
                continue;
            }
            let held = |founder: usize, occupier: usize| -> f64 {
                self.cities
                    .values()
                    .filter(|city| {
                        city.won_in_war && city.original_owner == founder && city.owner == occupier
                    })
                    .map(|city| if city.is_capital { 3.0 } else { 1.0 })
                    .fold(0.0, f64::max)
            };
            // They fade by 10 a turn in the Ancient era and 2 in the Future.
            // The offender's hold on a city taken from the aggrieved is one
            // term of the same change, `GRIEVANCES_POSSESS_CAPITAL_PER_TURN` 3
            // for its first Capital or `_NON_CAPITAL_` 1 for any other, and it
            // can outweigh the fading. The other way round it adds to it.
            // Capou Agha, posted in the Capital of the aggrieved, takes one more.
            let change = held(pid, offender)
                - held(offender, pid)
                - (10.0 - self.world_era.min(8) as f64)
                - self.vizier_effect_on(offender, pid, crate::name!("host_grievance_fade"));
            if let Some(amount) = self.players[pid].grievances.get_mut(&offender) {
                *amount += change;
            }
        }
        self.players[pid]
            .grievances
            .retain(|_, amount| *amount > 0.0);

        let partners: Vec<usize> = self.players[pid]
            .alliances
            .iter()
            .filter(|(_, alliance)| alliance.ends > turn)
            .map(|(partner, _)| *partner)
            .filter(|partner| pid < *partner)
            .collect();
        for partner in partners {
            let outgoing_route = self.routes.iter().any(|route| {
                route.ends > turn
                    && route.owner == pid
                    && self.cities.get(&route.dest).map(|city| city.owner) == Some(partner)
            });
            let incoming_route = self.routes.iter().any(|route| {
                route.ends > turn
                    && route.owner == partner
                    && self.cities.get(&route.dest).map(|city| city.owner) == Some(pid)
            });
            let Some(mut alliance) = self.players[pid].alliances.get(&partner).cloned() else {
                continue;
            };
            let partnership_bonus = |member: usize| {
                if self.government_sum(member, |effects| effects.alliance_points) > 0.0
                    || self.has_policy(member, "wisselbanken")
                {
                    0.25
                } else {
                    0.0
                }
            };
            // Prosperity Pact, a card of the league's rules. The game keeps
            // quarters of a point, and the card's row says 20.
            let pact = |member: usize| {
                self.policy_effect(member, crate::name!("alliance_points_per_turn"))
            };
            let khass_oda_bashi = |member: usize, host: usize| {
                self.vizier_effect_on(member, host, crate::name!("host_alliance_points"))
            };
            let same_society = self.players[pid].secret_society.is_some()
                && self.players[pid].secret_society == self.players[partner].secret_society;
            let common_enemy = self.players.iter().any(|other| {
                other.alive
                    && other.is_major()
                    && self.is_at_war(pid, other.id)
                    && self.is_at_war(partner, other.id)
            });
            let sumerian_joint_war = common_enemy
                && (self.players[pid].civ == "Sumeria" || self.players[partner].civ == "Sumeria");
            let trade =
                if outgoing_route { 0.25 } else { 0.0 } + if incoming_route { 0.25 } else { 0.0 };
            alliance.points += 1.0
                + trade * self.alliance_trade_multiplier(pid, partner)
                + partnership_bonus(pid)
                + partnership_bonus(partner)
                + pact(pid)
                + pact(partner)
                + khass_oda_bashi(pid, partner)
                + khass_oda_bashi(partner, pid)
                + if same_society { 0.5 } else { 0.0 }
                + if sumerian_joint_war { 0.5 } else { 0.0 };
            alliance.level = self.alliance_level(alliance.points);
            self.players[pid]
                .alliances
                .insert(partner, alliance.clone());
            self.players[partner]
                .alliances
                .insert(pid, alliance.clone());
            let first_key = Self::alliance_points_key(partner);
            let second_key = Self::alliance_points_key(pid);
            let stored_points = (alliance.points * 4.0).round() as i64;
            self.players[pid].counters.insert(first_key, stored_points);
            self.players[partner]
                .counters
                .insert(second_key, stored_points);
            if alliance.kind == "research"
                && alliance.level >= 2
                && self.shares_a_eureka_now(alliance.ends)
            {
                self.share_research_alliance_boosts(pid, partner);
            }
            if self.alliance_shares_sight(pid, partner, &alliance) {
                self.share_visibility_memories(&[pid, partner]);
            }
        }

        if !self.players[pid].is_major() {
            return;
        }
        if !self.rules.congress_meets() {
            // Nothing spends Favor there, so what a deed brought is no Favor.
            self.players[pid].diplomatic_favor = 0.0;
            return;
        }
        let favor = self.favor_per_turn(pid);
        self.players[pid].diplomatic_favor = (self.players[pid].diplomatic_favor + favor).max(0.0);
        *self.players[pid]
            .counters
            .entry("diplomatic_favor".to_string())
            .or_insert(0) += favor.max(0.0).floor() as i64;
    }

    /// The Diplomatic Favor a civilization makes a turn, below 0 where
    /// Grievances, capitals it holds and Carbon cost more than it earns. None
    /// where no World Congress meets.
    pub(crate) fn favor_per_turn(&self, pid: usize) -> f64 {
        if !self.rules.congress_meets() {
            return 0.0;
        }
        let government_favor = self.players[pid]
            .government
            .as_deref()
            .and_then(|government| self.rules.governments.get(government))
            .map(|government| government.diplomatic_favor_per_turn)
            .unwrap_or(0.0);
        // TRAIT_CIVILIZATION_FOUNDING_FATHERS grants TRAIT_WILD_CARD_FAVOR
        // (GovernmentSlotType=SLOT_WILDCARD, Amount=1). Count slots even
        // when the deck has not yet been seated.
        let wildcard_favor = if self.has_ability(pid, "founding_fathers") {
            self.gov_slots(pid).wildcard.max(0) as f64
        } else {
            0.0
        };
        let suzerains = self
            .players
            .iter()
            .filter(|minor| minor.is_city_state() && minor.alive)
            .filter(|minor| self.suzerain_of(minor.id) == Some(pid))
            .count() as f64;
        let alliance_favor = self.players[pid]
            .alliances
            .values()
            .filter(|alliance| alliance.ends > self.turn)
            .map(|alliance| alliance.level as f64)
            .sum::<f64>();
        let suzerain_multiplier = self.suzerain_diplomatic_favor_per_turn(pid);
        let buildings = self.empire_building_sum(pid, |building| {
            building
                .effects
                .get("diplomatic_favor")
                .copied()
                .unwrap_or(0.0)
        });
        // `FAVOR_PER_OWNED_ORIGINAL_CAPITAL` is about civilizations: on 149
        // logged turns holding a city-state's capital and no other, the live
        // host charged nothing.
        let occupied_original_capitals = self
            .cities
            .values()
            .filter(|city| city.owner == pid && city.is_capital && city.original_owner != pid)
            .filter(|city| !self.players[city.original_owner].is_minor)
            .count() as f64;
        let diplomatic_penalty = self.grievance_favor_penalty(pid)
            - self.rules.parameters.favor_per_owned_original_capital * occupied_original_capitals
            + self.carbon_favor_penalty(pid);
        // MONARCHY_STARFORT_FAVOR is a PLAYER_CITIES modifier gated on
        // REQUIREMENT_CITY_HAS_BUILDING BUILDING_STAR_FORT, so it pays per
        // qualifying city rather than once. Star Fort is Renaissance Walls.
        let walled_favor = self.gov_effects(pid).walled_city_diplomatic_favor;
        let walled_cities = if walled_favor == 0.0 {
            0.0
        } else {
            self.cities
                .values()
                .filter(|city| city.owner == pid)
                .filter(|city| {
                    self.city_has_active_building_family(city, crate::name!("renaissance_walls"))
                })
                .count() as f64
        };
        government_favor
            + wildcard_favor
            + walled_favor * walled_cities
            + suzerains * suzerain_multiplier
            + self.emissary_favor(pid)
            + self.amani_plaza_bonus(pid, crate::name!("favor_per_plaza_tier"))
            + alliance_favor
            + buildings
            + self.foreign_mission_favor(pid)
            + self.tourism_favor(pid)
            + self.diplomat_favor(pid)
            + self.policy_effect(pid, crate::name!("diplomatic_favor_per_turn"))
            + self.policy_effect(pid, crate::name!("favor_per_broadcast_center"))
                * self
                    .cities
                    .values()
                    .filter(|city| city.owner == pid)
                    .filter(|city| {
                        self.city_has_active_building_family(city, crate::name!("broadcast_center"))
                    })
                    .count() as f64
            - diplomatic_penalty
    }

    pub(in crate::game) fn cancel_trade_deals_with(&mut self, first: usize, second: usize) {
        self.active_trade_deals.retain(|deal| {
            !((deal.from == first && deal.to == second)
                || (deal.from == second && deal.to == first))
        });
        self.pending_deals.retain(|deal| {
            !((deal.from == first && deal.to == second)
                || (deal.from == second && deal.to == first))
        });
    }

    /// Whether an Emergency holds the war between the two: a peace binds both teams whole, and
    /// one of either side is still sworn to the other's defeat.
    pub(in crate::game) fn emergency_bars_peace(&self, pid: usize, other: usize) -> bool {
        let theirs = self.team_members(other);
        self.team_members(pid).iter().any(|ours| {
            theirs
                .iter()
                .any(|theirs| self.emergency_war_pair(*ours, *theirs))
        })
    }

    /// Whether the game's setup lets the two sign a friendship or an alliance.
    pub(in crate::game) fn pacts_open(&self, pid: usize, other: usize) -> bool {
        if self.no_duel_pacts && matches!((pid, other), (0, 1) | (1, 0)) {
            return false;
        }
        let barred = |seat| self.seats_without_pacts.contains(&seat);
        !(barred(pid) && barred(other))
    }

    /// EXPERIMENT: whether the lobby's house rule, one friend or ally a player, keeps the
    /// two apart: one of them has another already. Two who are friends may renew it.
    pub(in crate::game) fn exp_one_friend_bars(&self, pid: usize, other: usize) -> bool {
        let asked = |seat: usize| self.players[seat].counters.contains_key("exp_one_friend");
        let taken = |seat: usize, by: usize| {
            (self.players.iter().filter(|player| player.is_major()))
                .any(|third| ![seat, by].contains(&third.id) && self.are_friends(seat, third.id))
        };
        (asked(pid) || asked(other)) && (taken(pid, other) || taken(other, pid))
    }

    /// Whether the two may declare friendship: neither has denounced the other.
    pub(in crate::game) fn friendship_open(&self, pid: usize, other: usize) -> bool {
        self.pacts_open(pid, other)
            && !self.exp_one_friend_bars(pid, other)
            && !self.denounced_active(pid, other)
            && !self.denounced_active(other, pid)
    }

    /// Whether an offer of peace from `pid` is waiting for `other`'s answer.
    pub fn peace_offer_waits(&self, pid: usize, other: usize) -> bool {
        let asks = |deal: &DiplomaticDeal| deal.peace && (deal.from, deal.to) == (pid, other);
        self.pending_deals.iter().any(asks)
    }

    /// `Action::MakePeace`. A city-state signs as soon as a civilization asks. A civilization
    /// has to agree, so peace with one is an offer, and a city-state asks nobody
    /// (docs/FIDELITY.md, "Peace takes both sides").
    pub(in crate::game) fn do_sign_with_city_state(
        &mut self,
        pid: usize,
        other: usize,
    ) -> Result<(), String> {
        if self.players[pid].is_minor {
            return Err("a city-state does not ask for peace".into());
        }
        if self.players.get(other).is_some_and(Player::is_major) {
            return Err("they have to agree: offer them peace with propose_deal".into());
        }
        self.do_make_peace(pid, other)
    }

    #[cfg(test)]
    pub(crate) fn sign_test_peace(&mut self, first: usize, second: usize) {
        self.do_make_peace(first, second).unwrap();
        self.board_written();
    }

    pub(in crate::game) fn do_make_peace(
        &mut self,
        pid: usize,
        other: usize,
    ) -> Result<(), String> {
        if self.emergency_bars_peace(pid, other) {
            return Err("active Emergency members cannot make peace with its target".into());
        }
        let first_side = self.team_members(pid);
        let second_side = self.team_members(other);
        if !self.is_at_war(pid, other) {
            return Err("not at war".into());
        }
        // `is_at_war` also includes a city-state's derived participation in
        // its Suzerain's wars.  A bilateral peace with that city-state cannot
        // remove the principals' declared relation, so accepting it would do
        // nothing except emit another "made peace" event every turn.  Only a
        // pair that belongs to the explicit war may conclude it; derived
        // participants follow their controller back to peace automatically.
        let declared_war = first_side.iter().any(|first| {
            second_side
                .iter()
                .any(|second| self.at_war.contains(&pair(*first, *second)))
        });
        if !declared_war {
            return Err("a city-state's derived war must be settled by its Suzerain".into());
        }
        self.check_peace_timing(pid, other)?;
        self.conclude_peace(pid, other, Vec::new());
        Ok(())
    }

    /// A peace agreement in this compact diplomacy model accepts the current
    /// borders: cities held by either signatory are ceded, ending Occupation's
    /// ungarrisoned -5 Loyalty pressure. The game's own peace item puts every city
    /// occupied between the two into the deal as ceded (`41d0dc`), and taking that out puts
    /// it in as returned (`41faec`): there is no third way. Ceding one charges for it again.
    pub(in crate::game) fn conclude_peace(
        &mut self,
        first: usize,
        second: usize,
        mut terms: Vec<String>,
    ) {
        let first_side = self.team_members(first);
        let second_side = self.team_members(second);
        // A peace treaty binds for the shipped ten turns, and it binds every
        // pair the treaty covers. Without it the two sides can re-declare the
        // turn after signing, which is not a war — it is the same war, and it
        // reads in the log as a dozen of them.
        let holds_until =
            self.turn + self.standard_duration(self.rules.parameters.diplomacy_peace_min_turns);
        // WAR_WEARINESS_DECAY_PEACE_DECLARED: signing forgives a large block
        // of weariness outright, for both sides of the treaty.
        for &one in &first_side {
            for &other in &second_side {
                self.relieve_war_weariness(one, other);
                self.relieve_war_weariness(other, one);
            }
        }
        terms.push("Current borders recognized".to_string());
        terms.push(format!("Peace treaty through Turn {holds_until}"));
        let settlement = WarPeace {
            turn: self.turn,
            first,
            second,
            terms,
        };
        for war in self.wars.values_mut().filter(|war| {
            (first_side.contains(&war.aggressor) && second_side.contains(&war.defender))
                || (second_side.contains(&war.aggressor) && first_side.contains(&war.defender))
        }) {
            war.peace_terms.push(settlement.clone());
        }
        for first_member in &first_side {
            for second_member in &second_side {
                self.at_war.remove(&pair(*first_member, *second_member));
                self.peace_treaties
                    .insert(pair(*first_member, *second_member), holds_until);
            }
        }
        let (a, b) = (self.civ_name(first), self.civ_name(second));
        let message = format!("{a} made peace with {b}");
        for participant in first_side
            .iter()
            .copied()
            .chain(second_side.iter().copied())
        {
            self.note(participant, "Diplomacy", message.clone(), None);
        }
        let ceded: Vec<u32> = (self.cities.values())
            .filter(|city| {
                city.occupied_from.is_some_and(|former| {
                    (first_side.contains(&city.owner) && second_side.contains(&former))
                        || (second_side.contains(&city.owner) && first_side.contains(&former))
                })
            })
            .map(|city| city.id)
            .collect();
        for cid in ceded {
            self.cede_occupied_city(cid);
        }
        self.sync_war_log();
    }
}
