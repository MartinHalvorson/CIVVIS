//! Native competitions: the World Congress's scored contests between
//! civilizations.
//!
//! Opening and closing a native competition and the host's own
//! (`competition_vote`, `close_native_competition`,
//! `host_competition`, `replace_host_competitions`); whether a game meets a
//! competition's trait and a player can score it; scoring by holdings,
//! favor, Great Person points or the competition's own rule
//! (`score_*_competition`); and the diplomatic victory points a result
//! awards.
//!
//! The native award tiers follow the recorded host standings in
//! `docs/FIDELITY.md`. A host competition carries its own results.

use super::*;

#[cfg(test)]
mod aid_war_tests;
mod station;
mod world_games;
mod worlds_fair;

/// What the id of a vote on one of the Congress's competitions starts with.
const COMPETITION_VOTE: &str = "competition:";

/// Aid Requests are locked out for each target on its own.
fn aid_lockout_key(kind: &str, target: usize) -> String {
    format!("{kind}:{target}")
}

fn competition_title(kind: &str) -> &'static str {
    match kind {
        "EMERGENCY_WORLDS_FAIR" => "World's Fair",
        "EMERGENCY_WORLD_GAMES" => "World Games",
        "EMERGENCY_CLIMATE_ACCORDS" => "Climate Accords",
        "EMERGENCY_SPACE_STATION" => "International Space Station",
        _ => "Nobel Peace Prize",
    }
}

/// The two bands of `EmergencyRewards` below first place: `TopTier` and
/// `BottomTier`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CompetitionTier {
    Top,
    Bottom,
}

/// What a positive score earned. First place and the band are asked apart, so
/// a co-leader can have the first and not the top band.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CompetitionFinish {
    first: bool,
    tier: Option<CompetitionTier>,
}

/// Only positive scores count toward the cutoffs. First place is every score
/// that equals the best. The bands go by place, counted from zero, and equal
/// scores stand in player ID order.
fn competition_finishes(
    scores: &BTreeMap<usize, f64>,
) -> impl Iterator<Item = (usize, CompetitionFinish)> {
    let mut order: Vec<_> = scores
        .iter()
        .filter(|(_, score)| **score > 0.0)
        .map(|(&player, &score)| (player, score))
        .collect();
    order.sort_by_shared(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let count = order.len();
    let best = order.first().map_or(0.0, |entry| entry.1);
    order
        .into_iter()
        .enumerate()
        .map(move |(place, (player, score))| {
            let tier = if place <= count / 4 {
                Some(CompetitionTier::Top)
            } else if place <= count / 2 {
                Some(CompetitionTier::Bottom)
            } else {
                None
            };
            let first = score == best;
            (player, CompetitionFinish { first, tier })
        })
}

impl Game {
    /// Replace the current live-host competition snapshot. The production
    /// catalog persists beyond an ordinary read-only memo scope, so a host
    /// competition starting or ending must explicitly retire any menu cached
    /// before the new snapshot arrived.
    pub(crate) fn replace_host_competitions(&mut self, competitions: Vec<HostCompetition>) {
        if *self.host_competitions != competitions {
            self.host_competitions = Arc::new(competitions);
            self.query_memo.producible.borrow_mut().clear();
        }
    }

    /// Whether [`Self::host_competition`] can answer `pid` for any kind.
    pub(crate) fn any_host_competition(&self, pid: usize) -> bool {
        self.running_competitions().next().is_some()
            || (pid == 0 && self.host_competitions.iter().any(|c| c.ends > self.turn))
    }

    /// The current host competition of this mirrored seat, if it is still
    /// active. Host player ids do not match generated CIVVIS seats, so the
    /// mirror intentionally supplies opportunities for seat zero only.
    pub fn host_competition(&self, pid: usize, kind: &str) -> Option<HostCompetition> {
        // A competition CIVVIS is running itself answers for every seat, and
        // presents in the same shape a mirrored one does — so the production
        // catalog and the AI's valuation cannot tell them apart and neither
        // needed changing.
        let mut natives = self
            .running_competitions()
            .filter(|running| running.kind == kind)
            .peekable();
        if natives.peek().is_some() {
            // Two civilizations can ask for the same aid at once. One project
            // scores for both; the later one is on the menu longer.
            let native = natives
                .filter(|running| running.admits(pid) && !self.leaves_the_aid_request(pid, running))
                .max_by_key(|running| running.ends)?;
            let ours = native.scores.get(&pid).copied().unwrap_or(0.0);
            let leader = native.scores.values().copied().fold(0.0, f64::max);
            let rival = native
                .scores
                .iter()
                .filter(|(member, _)| **member != pid)
                .map(|(_, score)| *score)
                .reduce(f64::max);
            return Some(HostCompetition {
                kind: native.kind.clone(),
                ends: native.ends,
                ours,
                leader,
                rival,
            });
        }
        (pid == 0)
            .then(|| {
                self.host_competitions
                    .iter()
                    .find(|competition| competition.kind == kind && competition.ends > self.turn)
                    .cloned()
            })
            .flatten()
    }

    /// Whether `pid` never sends the Gold gift that takes first place on an Aid
    /// Request's last turns (`ai/player/aid.rs`): a calibrated rival seat
    /// ([`GameOptions::ai_leaves_the_statue`]). Live rivals score with Send Aid
    /// projects, 200 at a time. `false` for every other seat.
    pub fn sends_no_aid_gift(&self, pid: usize) -> bool {
        self.ai_leaves_the_statue && self.calibrated_rival_seat(pid)
    }

    /// Whether a calibrated rival seat leaves this Aid Request alone, as the
    /// live field leaves most of them. In 94 finished live requests (189
    /// six-player games with the Diplomatic victory on, 2026-12-12 to 12-23)
    /// any rival had scored in 10 of the 52 opened before turn 115 on Online
    /// and in 19 of the 42 opened later; our seat led 64. The native chairs
    /// play our own genome, answered all of 121 and left our seat 0.06
    /// competition points a game (207 Deity games).
    ///
    /// One draw a request, at those two rates and the same for every chair, so
    /// it holds for as long as the request runs.
    fn leaves_the_aid_request(&self, pid: usize, running: &Competition) -> bool {
        if !self.sends_no_aid_gift(pid)
            // A field that contests the leader answers every request once the
            // leader holds twelve points.
            || self.contests_the_leader(pid, 12)
            || !matches!(
                running.kind.as_str(),
                "EMERGENCY_SEND_AID" | "EMERGENCY_SEND_MILITARY_AID"
            )
        {
            return false;
        }
        let opened = running.ends.saturating_sub(self.standard_duration(30));
        let answered_pct = if opened < self.standard_duration(172) {
            19
        } else {
            45
        };
        // SplitMix64's finalizer over the game and the request.
        let mut draw = self
            .seed
            .wrapping_add(u64::from(running.ends))
            .wrapping_mul(0x9e37_79b9_7f4a_7c15);
        draw = (draw ^ (draw >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        draw = (draw ^ (draw >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        (draw ^ (draw >> 31)) % 100 >= answered_pct
    }

    /// The competitions CIVVIS can seat itself, with the Diplomatic Victory
    /// Points Gathering Storm pays their winner.
    ///
    /// Every field is read off the installed Gathering Storm ruleset —
    /// `EmergencyAlliances` for the trigger, `Duration` and `LockoutTime`, that
    /// row's `TargetRequirementSet` for the era window, `EmergencyScoreSources`
    /// for what counts, and `EmergencyRewards` joined to `ModifierArguments`
    /// for the award:
    ///
    /// | competition | era | scores | first place |
    /// |---|---|---|---|
    /// | World's Fair | Modern only | Great Person Points per turn | 1 point, 50 Favor |
    /// | World Games | Atomic+ | athletes project, Stadiums and Aquatics Centers per turn | 1 point, 50 Favor |
    /// | Climate Accords | Information+ | CO2 under the biggest polluter's each turn, and the three decommissioning projects | 2 points, 100 Favor |
    /// | International Space Station | Future+ | astronauts project, Spaceports and Campuses per turn | 1 point, 50 Favor |
    /// | Nobel Peace Prize | Industrial+, Sweden in the game | Diplomatic Favor per turn | 1 point |
    /// | Send Aid | any | the aid project, Gold gifts, less 30 a turn at war with the target | 2 points, 100 Favor |
    /// | Send Military Aid | any | the same, less 200 a turn at war with the target | 2 points, 100 Favor |
    ///
    /// ⚠ **The Nobel prizes for Literature and Physics are deliberately absent
    /// and are not a gap.** They are scored competitions like the rest, but
    /// `EmergencyRewards` gives neither of them a
    /// `NON_EMERGENCY_FIRST_PLACE_VICTORY_POINT` row — Literature's first place
    /// takes cheaper Rock Bands and Physics' a technology boost — so neither is
    /// a source of a Diplomatic Victory Point at all. Only Peace is.
    ///
    /// `lockout` counts real turns at every speed. World Games and Climate
    /// Accords that passed on Online came back after 80 turns 135 times and
    /// never sooner: the 20 they run and 60 more. A refused one came back after
    /// 60 (41 times).
    pub(in crate::game) const NATIVE_COMPETITIONS: &'static [NativeCompetitionSpec] = &[
        NativeCompetitionSpec {
            kind: "EMERGENCY_SPACE_STATION",
            diplomatic_victory_points: 1,
            top_tier_favor: 50.0,
            bottom_tier_favor: 0.0,
            scoring: &[
                CompetitionScoreSource::Project,
                CompetitionScoreSource::DistrictPerTurn {
                    district: "spaceport",
                    amount: 5.0,
                },
                CompetitionScoreSource::DistrictPerTurn {
                    district: "campus",
                    amount: 1.0,
                },
            ],
            trigger: NativeCompetitionTrigger::Congress,
            duration: 29,
            lockout: 60,
            minimum_world_era: 8,
            maximum_world_era: None,
            required_civilization_ability: None,
        },
        NativeCompetitionSpec {
            kind: "EMERGENCY_CLIMATE_ACCORDS",
            diplomatic_victory_points: 2,
            top_tier_favor: 100.0,
            bottom_tier_favor: 50.0,
            scoring: &[
                CompetitionScoreSource::Co2BelowThePolluter,
                CompetitionScoreSource::Project,
            ],
            trigger: NativeCompetitionTrigger::Congress,
            duration: 29,
            lockout: 60,
            minimum_world_era: 7,
            maximum_world_era: None,
            required_civilization_ability: None,
        },
        NativeCompetitionSpec {
            kind: "EMERGENCY_WORLD_GAMES",
            diplomatic_victory_points: 1,
            top_tier_favor: 50.0,
            bottom_tier_favor: 0.0,
            scoring: &[
                CompetitionScoreSource::Project,
                CompetitionScoreSource::BuildingPerTurn {
                    building: "stadium",
                    amount: 1.0,
                },
                CompetitionScoreSource::BuildingPerTurn {
                    building: "aquatics_center",
                    amount: 1.0,
                },
            ],
            trigger: NativeCompetitionTrigger::Congress,
            duration: 29,
            lockout: 60,
            minimum_world_era: 6,
            maximum_world_era: None,
            required_civilization_ability: None,
        },
        NativeCompetitionSpec {
            kind: "EMERGENCY_WORLDS_FAIR",
            diplomatic_victory_points: 1,
            top_tier_favor: 50.0,
            bottom_tier_favor: 0.0,
            scoring: &[CompetitionScoreSource::GreatPersonPointsPerTurn],
            trigger: NativeCompetitionTrigger::Congress,
            duration: 29,
            lockout: 60,
            minimum_world_era: 5,
            maximum_world_era: Some(5),
            required_civilization_ability: None,
        },
        // Sweden's `TRAIT_CIVILIZATION_NOBEL_PRIZE` is the whole reason the
        // Nobel prizes exist in a game: `NOBEL_PRIZE_TARGET_REQUIREMENTS` tests
        // `REQUIREMENT_GAME_HAS_CIVILIZATION_OR_LEADER_TRAIT` for it. Without
        // Sweden on the board the congress never offers one, which is why this
        // competition is rare rather than a route every empire has.
        NativeCompetitionSpec {
            kind: "EMERGENCY_NOBEL_PRIZE_PEACE",
            diplomatic_victory_points: 1,
            top_tier_favor: 0.0,
            bottom_tier_favor: 0.0,
            scoring: &[CompetitionScoreSource::DiplomaticFavorPerTurn],
            trigger: NativeCompetitionTrigger::Congress,
            duration: 29,
            lockout: 60,
            minimum_world_era: 4,
            maximum_world_era: None,
            required_civilization_ability: Some("nobelinstitution"),
        },
        NativeCompetitionSpec {
            kind: "EMERGENCY_SEND_AID",
            diplomatic_victory_points: 2,
            top_tier_favor: 100.0,
            bottom_tier_favor: 50.0,
            scoring: &[
                CompetitionScoreSource::Project,
                CompetitionScoreSource::GoldGift,
                CompetitionScoreSource::WarWithTargetPerTurn { cost: 30.0 },
            ],
            trigger: NativeCompetitionTrigger::RandomDisasterPopulationLoss,
            duration: 30,
            lockout: 30,
            minimum_world_era: 0,
            maximum_world_era: None,
            required_civilization_ability: None,
        },
        NativeCompetitionSpec {
            kind: "EMERGENCY_SEND_MILITARY_AID",
            diplomatic_victory_points: 2,
            top_tier_favor: 100.0,
            bottom_tier_favor: 50.0,
            scoring: &[
                CompetitionScoreSource::Project,
                CompetitionScoreSource::GoldGift,
                CompetitionScoreSource::WarWithTargetPerTurn { cost: 200.0 },
            ],
            trigger: NativeCompetitionTrigger::WarWithGrievances,
            duration: 30,
            lockout: 30,
            minimum_world_era: 0,
            maximum_world_era: None,
            required_civilization_ability: None,
        },
    ];

    pub(in crate::game) fn native_competition(
        kind: &str,
    ) -> Option<&'static NativeCompetitionSpec> {
        Self::NATIVE_COMPETITIONS
            .iter()
            .find(|competition| competition.kind == kind)
    }

    /// The Diplomatic Victory Points this competition's first place pays, or
    /// zero for a competition CIVVIS does not seat itself.
    ///
    /// The table above is the authority on what a competition is worth to the
    /// diplomatic race; a planner that wants to price those points must not
    /// carry its own copy of it. See `AdvancedAi::competition_victory_point_value`.
    pub fn competition_victory_points(kind: &str) -> i64 {
        Self::native_competition(kind).map_or(0, |spec| spec.diplomatic_victory_points)
    }

    /// Every competition CIVVIS runs that is still open: the Congress's own and
    /// the Aid Requests.
    pub(crate) fn running_competitions(&self) -> impl Iterator<Item = &Competition> {
        self.competition
            .iter()
            .chain(&self.aid_requests)
            .filter(|running| running.ends > self.turn)
    }

    /// `EMERGENCY_TRIGGER_PLAYER_LOSES_POP_TO_RANDOM_EVENT` and
    /// `EMERGENCY_TRIGGER_WAR_WITH_GRIEVANCES`: `target` asks the World
    /// Congress for aid, and a Special Session votes on it. Of 1,828 votes in
    /// live games 303 refused it.
    ///
    /// One request at a time for each target, which asks again `LockoutTime`
    /// turns after the last one opened: 60 live repeats came 31 turns or more
    /// after it and two sooner. A refused one may be asked again at once. The first
    /// Congress sits in the Medieval Era; the earliest of 126 live requests
    /// opened on turn 55 (189 games on Online, 2026-12-12 to 12-23).
    pub(in crate::game) fn ask_for_aid(
        &mut self,
        target: usize,
        trigger: NativeCompetitionTrigger,
    ) {
        if !self.native_competitions
            || !self.victory_eligible(target)
            || !self.emergencies_are_heard_against(target)
        {
            return;
        }
        let Some(spec) = Self::NATIVE_COMPETITIONS
            .iter()
            .find(|spec| spec.trigger == trigger)
        else {
            return;
        };
        let kind = match trigger {
            NativeCompetitionTrigger::WarWithGrievances => "send_military_aid",
            _ => "send_aid",
        };
        let asked = self
            .pending_emergencies
            .iter()
            .any(|request| request.kind == kind && request.target == target)
            || self
                .running_competitions()
                .any(|running| running.kind == spec.kind && running.target == Some(target));
        let locked = self
            .competition_lockout_until
            .get(&aid_lockout_key(spec.kind, target))
            .is_some_and(|until| self.turn < *until);
        let capital = self.cities.palace_city_id(target);
        let Some(capital) = capital.filter(|_| !asked && !locked) else {
            return;
        };
        let eligible: BTreeSet<usize> = self
            .players
            .iter()
            .filter(|player| player.id != target && self.victory_eligible(player.id))
            .map(|player| player.id)
            .collect();
        if eligible.is_empty() {
            return;
        }
        let id = self.next_id;
        self.next_id += 1;
        self.pending_emergencies.push(EmergencyProposal {
            id,
            kind: kind.to_string(),
            target,
            city: capital,
            original_owner: target,
            eligible,
            requested: self.turn,
            religion: None,
            called_by: None,
        });
    }

    /// A request that passed: those who voted for it send aid.
    pub(in crate::game) fn open_aid_request(
        &mut self,
        kind: &str,
        target: usize,
        members: BTreeSet<usize>,
    ) {
        if std::env::var_os("HX_AID").is_some() {
            let war: Vec<usize> = (0..self.players.len())
                .filter(|p| self.players[*p].is_major() && *p != target && self.is_at_war(*p, target))
                .collect();
            println!("AIDOPEN {} {} {kind} target {target} members {members:?} war {war:?}", self.seed, self.turn);
        }
        let kind = match kind {
            "send_military_aid" => "EMERGENCY_SEND_MILITARY_AID",
            _ => "EMERGENCY_SEND_AID",
        };
        let (duration, lockout) =
            Self::native_competition(kind).map_or((30, 30), |spec| (spec.duration, spec.lockout));
        self.competition_lockout_until
            .insert(aid_lockout_key(kind, target), self.turn + lockout);
        self.aid_requests.push(Competition {
            kind: kind.to_string(),
            ends: self.turn + self.standard_duration(duration),
            target: Some(target),
            scores: BTreeMap::new(),
            members,
        });
        self.query_memo.producible.borrow_mut().clear();
    }

    /// The competitions the next regular session may vote on. In 3,500 live
    /// sessions nothing was offered while locked, and one time nothing was
    /// though a competition was free.
    pub(in crate::game) fn competitions_on_offer(&self) -> Vec<&'static NativeCompetitionSpec> {
        if !self.native_competitions || self.competition.is_some() {
            return Vec::new();
        }
        Self::NATIVE_COMPETITIONS
            .iter()
            .filter(|competition| {
                competition.trigger == NativeCompetitionTrigger::Congress
                    && competition.offered_in_world_era(self.world_era)
                    && self.game_meets_competition_trait(competition)
                    && self
                        .competition_lockout_until
                        .get(competition.kind)
                        .is_none_or(|until| self.turn >= *until)
            })
            .collect()
    }

    /// One of the free competitions, drawn at random, as a vote for the session
    /// that is opening. With two free, live games took the World Games 15 times
    /// and the Climate Accords 12.
    pub(in crate::game) fn competition_vote(&mut self) -> Option<CongressResolution> {
        let free = self.competitions_on_offer();
        let index = match free.len() {
            0 => return None,
            1 => 0,
            free => self.rng.below(free),
        };
        let kind = free[index].kind;
        Some(CongressResolution {
            id: format!("{COMPETITION_VOTE}{kind}"),
            title: competition_title(kind).to_string(),
            choices: vec!["A:support".to_string(), "B:oppose".to_string()],
            ballots: BTreeMap::new(),
        })
    }

    /// The competition a resolution would open.
    pub(crate) fn competition_voted_on(resolution: &str) -> Option<&str> {
        resolution.strip_prefix(COMPETITION_VOTE)
    }

    /// Open the competition with those who voted for it, or lock it out when it
    /// is refused, `LockoutTime` turns from the session's opening.
    pub(in crate::game) fn resolve_competition_vote(
        &mut self,
        kind: &str,
        resolution: &CongressResolution,
        convened: u32,
    ) {
        let votes = |side: (&str, &str)| -> u32 {
            resolution
                .ballots
                .values()
                .filter(|(choice, _)| Self::congress_choice_parts(choice) == side)
                .map(|(_, votes)| *votes)
                .sum()
        };
        let passed = votes(("A", "support")) > votes(("B", "oppose"));
        let mut members = BTreeSet::new();
        for (voter, (choice, votes)) in &resolution.ballots {
            let supported = Self::congress_choice_parts(choice) == ("A", "support");
            if supported != passed {
                self.players[*voter].diplomatic_favor += self.congress_vote_cost(*votes);
            } else if supported && self.victory_eligible(*voter) {
                members.insert(*voter);
            }
        }
        if members.is_empty() {
            if let Some(spec) = Self::native_competition(kind) {
                self.competition_lockout_until
                    .insert(kind.to_string(), convened + spec.lockout);
            }
        } else {
            self.open_competition(kind, members);
        }
    }

    /// Open one of the Congress's competitions for `members`, or for every
    /// major when there are none.
    pub(in crate::game) fn open_competition(&mut self, kind: &str, members: BTreeSet<usize>) {
        let duration = Self::native_competition(kind).map_or(29, |spec| spec.duration);
        self.competition = Some(Competition {
            kind: kind.to_string(),
            ends: self.turn + self.standard_duration(duration),
            target: None,
            scores: BTreeMap::new(),
            members,
        });
        self.query_memo.producible.borrow_mut().clear();
    }

    /// Whether the game contains the civilization a competition's emergency
    /// requires before it exists at all.
    ///
    /// `NOBEL_PRIZE_TARGET_REQUIREMENTS` tests
    /// `REQUIREMENT_GAME_HAS_CIVILIZATION_OR_LEADER_TRAIT` for
    /// `TRAIT_CIVILIZATION_NOBEL_PRIZE`, which `CivilizationTraits` gives to
    /// `CIVILIZATION_SWEDEN` alone. A game with no Sweden in it never sees a
    /// Nobel prize, and that is the shipped rule rather than a simplification.
    pub(in crate::game) fn game_meets_competition_trait(
        &self,
        competition: &NativeCompetitionSpec,
    ) -> bool {
        let Some(ability) = competition.required_civilization_ability else {
            return true;
        };
        self.players
            .iter()
            .any(|player| self.has_ability(player.id, ability))
    }

    /// Add `amount` to this seat's score, if the running competition counts
    /// `source`.
    ///
    /// ⚠ **Nothing is paid on the mirrored path.** `competition` is set only by
    /// native seating; a mirrored competition lives in `host_competitions`, and
    /// the host has already counted its own score and paid its own award.
    pub(in crate::game) fn score_native_competition(
        &mut self,
        pid: usize,
        source: CompetitionScoreSource,
        amount: f64,
    ) {
        if !amount.is_finite() || amount <= 0.0 || !self.victory_eligible(pid) {
            return;
        }
        let turn = self.turn;
        for running in self.competition.iter_mut().chain(&mut self.aid_requests) {
            if running.ends > turn
                && running.admits(pid)
                && Self::native_competition(&running.kind).is_some_and(|spec| spec.counts(source))
            {
                *running.scores.entry(pid).or_insert(0.0) += amount;
            }
        }
    }

    /// A Gold gift counts for the request of the civilization it went to.
    pub(in crate::game) fn score_aid_gift(&mut self, pid: usize, target: usize, gold: f64) {
        if !gold.is_finite() || gold <= 0.0 || !self.victory_eligible(pid) {
            return;
        }
        let turn = self.turn;
        for running in &mut self.aid_requests {
            if running.ends > turn && running.target == Some(target) && running.admits(pid) {
                *running.scores.entry(pid).or_insert(0.0) += gold;
            }
        }
    }

    /// A finished project counts in every competition that lists it.
    pub(in crate::game) fn score_competition_project(
        &mut self,
        pid: usize,
        spec: &crate::rules::ProjectSpec,
    ) {
        if spec.competition_score <= 0.0 || !self.victory_eligible(pid) {
            return;
        }
        let turn = self.turn;
        for running in self.competition.iter_mut().chain(&mut self.aid_requests) {
            if running.ends > turn
                && running.admits(pid)
                && spec
                    .host_competition_kinds()
                    .any(|kind| kind == running.kind)
            {
                *running.scores.entry(pid).or_insert(0.0) += spec.competition_score;
            }
        }
    }

    /// The World's Fair's eight `WORLDS_FAIR_SCORE_GPP_*` rows: one point per
    /// Great Person Point generated this turn, whatever the class.
    ///
    /// ⚠ This counts **points**, not people. Every row is `ScoreAmount="1"`
    /// against a `FromGreatPerson` class, and their shared description is
    /// `LOC_EMERGENCY_SCORE_GPP_DESC`, "Generating Great People Points Per
    /// Turn". Counting recruits instead — which is what CIVVIS did until this
    /// change — reads the same table two orders of magnitude too small, and
    /// leaves a 29-turn competition to be decided by whether two empires each
    /// happened to claim one person, which would put them both in first.
    pub(in crate::game) fn score_great_person_point_competition(
        &mut self,
        pid: usize,
        points: f64,
    ) {
        self.score_native_competition(
            pid,
            CompetitionScoreSource::GreatPersonPointsPerTurn,
            points,
        );
    }

    /// `NOBEL_PRIZE_PEACE_SCORE_FROM_FAVOR`: one point per Diplomatic Favor
    /// generated this turn.
    ///
    /// The score source is described "Generating [ICON_Favor] Diplomatic
    /// Favor", the same "Generating … Per Turn" cadence the World's Fair uses,
    /// so it is this turn's favor *income* — what `process_diplomacy` computes
    /// and banks in the `diplomatic_favor` counter. It is deliberately not the
    /// balance, and deliberately not favor that merely arrives: a congress
    /// refund, a trade, or an emergency award is not favor the empire
    /// generated.
    pub(in crate::game) fn score_favor_competition(&mut self, pid: usize, favor: f64) {
        self.score_native_competition(pid, CompetitionScoreSource::DiplomaticFavorPerTurn, favor);
    }

    /// The `FromDistrict` and `FromBuilding` rows, which pay for *maintaining*
    /// what they name and therefore accrue every turn the competition runs.
    ///
    /// The International Space Station awards five points per Spaceport
    /// and one per Campus each turn. A completed Seowon or Observatory is a
    /// Campus for this purpose. Pillaged districts still score on the live
    /// board. A foundation has yet to earn its first point.
    ///
    /// The World Games awards one point per Stadium or Aquatics Center.
    /// These holdings can earn a prize even when nobody trains athletes.
    ///
    /// War with an Aid Request's target is charged here too, and can take a
    /// score below zero.
    pub(in crate::game) fn score_competition_holdings(&mut self, pid: usize) {
        // ⚠ Majors only. `begin_turn` runs for every seat, and a city-state
        // holds Campuses like anyone else — but an emergency's members are the
        // majors, and a city-state that outscored them would take a Diplomatic
        // Victory Point off the board for nobody.
        if !self.victory_eligible(pid) {
            return;
        }
        let running: Vec<(
            &'static str,
            &'static [CompetitionScoreSource],
            Option<usize>,
        )> = self
            .running_competitions()
            .filter(|running| running.admits(pid))
            .filter_map(|running| {
                let spec = Self::native_competition(&running.kind)?;
                Some((spec.kind, spec.scoring, running.target))
            })
            .collect();
        for (kind, scoring, target) in running {
            let held: f64 = scoring
                .iter()
                .map(|source| self.competition_holding(pid, target, source))
                .sum();
            if held == 0.0 {
                continue;
            }
            if let Some(running) = self
                .competition
                .iter_mut()
                .chain(&mut self.aid_requests)
                .find(|running| running.kind == kind && running.target == target)
            {
                *running.scores.entry(pid).or_insert(0.0) += held;
            }
        }
    }

    /// What one score source pays `pid` this turn for what it holds.
    fn competition_holding(
        &self,
        pid: usize,
        target: Option<usize>,
        source: &CompetitionScoreSource,
    ) -> f64 {
        match source {
            CompetitionScoreSource::DistrictPerTurn { district, amount } => {
                let district = Name::new(district);
                let cities = self
                    .cities
                    .values()
                    .filter(|city| {
                        city.owner == pid && self.city_has_district_family(city, district)
                    })
                    .count();
                amount * cities as f64
            }
            CompetitionScoreSource::BuildingPerTurn { building, amount } => {
                let building = Name::new(building);
                let cities = self
                    .cities
                    .values()
                    .filter(|city| city.owner == pid && city.buildings.contains(&building))
                    .count();
                amount * cities as f64
            }
            CompetitionScoreSource::Co2BelowThePolluter => {
                (self.co2_polluter_rate() - self.players[pid].co2_this_turn).max(0.0)
            }
            CompetitionScoreSource::WarWithTargetPerTurn { cost }
                if target.is_some_and(|target| self.is_at_war(pid, target)) =>
            {
                -cost
            }
            _ => 0.0,
        }
    }

    /// `CLIMATE_ACCORDS_SCORE_CO2`: the most CO2 any competing major emitted
    /// on its last turn. The members are the majors still in the race; the
    /// competition's target, if any, is one of them as for every other row.
    pub(in crate::game) fn co2_polluter_rate(&self) -> f64 {
        self.players
            .iter()
            .filter(|player| self.victory_eligible(player.id))
            .map(|player| player.co2_this_turn)
            .fold(0.0, f64::max)
    }

    /// Pay the finished native competition once. A mirrored competition
    /// lives in `host_competitions` and the host has already paid it.
    pub(in crate::game) fn close_native_competition(&mut self) {
        let turn = self.turn;
        let mut over: Vec<Competition> = self
            .competition
            .take_if(|running| turn >= running.ends)
            .into_iter()
            .collect();
        self.aid_requests.retain(|running| {
            let open = turn < running.ends;
            if !open {
                over.push(running.clone());
            }
            open
        });
        for running in over {
            self.pay_native_competition(running);
        }
    }

    /// The lasting prizes a live game has paid `pid`, all of them at each call.
    pub(crate) fn set_host_competition_prizes(&mut self, pid: usize, results: &[HostResult]) {
        self.forget_world_games_tourism(pid);
        self.forget_station_awards(pid);
        for result in results {
            let finish = competition_finishes(&result.scores)
                .find(|(player, _)| *player == result.us)
                .map(|(_, finish)| finish);
            let Some(finish) = finish else {
                continue;
            };
            match result.kind.as_str() {
                "EMERGENCY_WORLD_GAMES" => self.award_world_games_tourism(pid, finish),
                "EMERGENCY_SPACE_STATION" => {
                    if finish.first {
                        self.award_station_flight(pid, result.turn);
                    }
                    self.award_station_production(pid, finish.tier);
                }
                _ => {}
            }
        }
    }

    fn pay_native_competition(&mut self, running: Competition) {
        let spec = Self::native_competition(&running.kind).copied();
        let kind = running.kind.clone();
        if let Some(spec) = spec {
            if std::env::var_os("HX_AID").is_some() {
                println!("AIDPAY {} {} {kind} target {:?} scores {:?} gold {:?}", self.seed, self.turn, running.target, running.scores,
                    self.players.iter().filter(|p| p.is_major()).map(|p| p.gold as i64).collect::<Vec<_>>());
            }
            for (pid, finish) in competition_finishes(&running.scores) {
                let favor = match finish.tier {
                    Some(CompetitionTier::Top) => spec.top_tier_favor,
                    Some(CompetitionTier::Bottom) => spec.bottom_tier_favor,
                    None => 0.0,
                };
                self.players[pid].diplomatic_favor += self.emergency_favor(pid, favor);
                if kind == "EMERGENCY_WORLDS_FAIR" {
                    self.award_worlds_fair(pid, finish);
                }
                if kind == "EMERGENCY_WORLD_GAMES" {
                    self.award_world_games_tourism(pid, finish);
                }
                if finish.first {
                    self.players[pid].dvp += spec.diplomatic_victory_points;
                    self.tally_dvp(pid, "competition", spec.diplomatic_victory_points);
                    if kind == "EMERGENCY_SPACE_STATION" {
                        self.award_station_flight(pid, self.turn);
                    }
                    self.add_historic_moment(pid, "MOMENT_PLAYER_EARNED_DIPLOMATIC_VICTORY_POINT");
                }
                if kind == "EMERGENCY_SPACE_STATION" {
                    self.award_station_production(pid, finish.tier);
                }
            }
        }
        if let Some(spec) = spec.filter(|_| running.target.is_none()) {
            self.competition_lockout_until
                .insert(kind, self.turn + spec.lockout);
        }
        self.query_memo.producible.borrow_mut().clear();
    }
}
