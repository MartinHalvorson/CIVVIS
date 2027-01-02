//! A rival that runs away with the Culture race is fought before it wins, and
//! one with more bonuses than ours as soon as it starts.
//!
//! A Culture Victory needs more visiting tourists than any other civilization
//! has at home, and each of us sends them faster to a friend: an alliance or
//! Open Borders adds a quarter to its Tourism here, a trade route either way
//! another quarter. One King rival that kept to Culture against three default
//! seats had both from nearly all of us by turn 105, and won 67 of 80 games
//! around turn 129. The denial layer saw it coming in time and could not act: 38
//! of its 40 warnings ended "barred: we are declared friends".
//!
//! So such a rival gets no new friendship or alliance from its first visitors
//! on, and once a quarter of its race is run it gets war. War cancels the Open
//! Borders and the routes. No siege is sent, so nothing else we were doing
//! stops, and there is no peace while its race stands that far along.
//!
//! The bonuses count only where a third civilization has none either: one seat
//! among three King rivals won 27 of 150 games with the war and without it, and
//! held a city fewer.
//!
//! A person has no bonuses, however strong they play, so **a rival that runs
//! away** gets the same answer whoever it is ([`AdvancedAi::knows_most`]): one
//! that leads the Culture race and has more technologies and civics than anybody
//! else. An ordinary Culture leader is behind on those. No new pact from a tenth
//! of the race on, war from a quarter. The default player with King's bonuses,
//! which its rivals could not see, won 86 of 100 four-player games before and
//! 64 now. `docs/VICTORY_GENES.md`, section 12, has the tables.
//!
//! **Among three, a seat that plays for Science answers whoever leads the Culture
//! race**, the ordinary leader too (2026-12-26). Among equals Culture is won some
//! 15 turns before Science, so that race is what beats such a seat most often. One
//! MoonshotMaxxer among three players at King won 96 of 300 games this way and 72
//! of the same games without it.
//!
//! **The whole table answers an ordinary leader** (2026-12-30), at any size but a
//! duel and on any plan ([`AdvancedAi::answers_an_ordinary_leader`]). One seat that
//! kept to Culture won 135 of 300 four-player games against three that let it be and
//! 17 against three that did not, and 67 and 10 of 200 with six. One seat alone that
//! does it loses nothing by it. Free seats spare each other: most of them play for
//! Culture, and a table that fought its own leader lost more games to a stranger.
//!
//! **The seat that plays for Religion stays out of it when the leader is a person**
//! (2026-12-31, [`AdvancedAi::converts_a_person`]). At war they may condemn every
//! Missionary it sends. The others fight as before. A strong person among four won 187
//! of 300 games against three that all fought and 149 against two that did.
//!
//! Part of `adaptive-early-victory`. A live Civilization VI seat keeps the
//! genes it was given, with one exception: **the Workshop's rivals answer a person
//! who runs away with the game** ([`AdvancedAi::a_person_runs_away`]). Whoever knows
//! more than anybody else, in any race, gets no new friendship or alliance from
//! them, and one that leads the Culture race as well gets the war above. Before,
//! every rival renewed its friendship with the person until the last turn, and
//! no answer to a Science or Culture race was legal. `docs/CIV6_WORKSHOP.md` has
//! the measurement.
use super::*;

/// Percent of its Culture race a rival has run when we go to war with it.
const WAR_AT_PERCENT: i64 = 25;

/// Fewer visitors than this are no race yet, whatever the percentage.
const WAR_AT_VISITORS: i64 = 3;

/// Percent of its Culture race from which the leader of it can be answered.
const LEADER_AT_PERCENT: i64 = 10;

/// Wait for a real pool of domestic tourists. A lead of a visitor or
/// two on the first turns can otherwise double a small count.
const THEATERS_AT_HOME: i64 = 12;

/// The Culture leader needs this share of the runner-up's domestic
/// tourists to justify tying up other cities in the race for Writers.
const THEATERS_AT_PERCENT: i64 = 140;

/// Technologies and civics of a runaway rival, in percent of the most any other
/// civilization has.
const RUNAWAY_KNOWS_PERCENT: usize = 104;

/// Technologies and civics a person knows before a live rival calls them a
/// runaway. Below it one technology more is already that lead.
const PERSON_RUNS_FROM: usize = 40;

/// On large No-Barbarians planning boards under BBG, bar new Friendships and
/// Alliances once a rival enters Renaissance+ with meaningful early tourism so
/// seats do not lock into 15-30 turn Open Borders pacts right before a fast
/// Online-speed Culture finish (Series 5 Game 1 Greece t95, Game 4 Mapuche t88)
/// without breaking Medieval Research/Cultural Alliances with peaceful neighbors.
const EARLY_CULTURE_ERA: usize = 3;
const EARLY_CULTURE_TOURISTS: i64 = 6;
const EARLY_CULTURE_PRESSURE: i32 = 12;

/// On large No-Barbarians planning boards, keep any active war (chosen or
/// unchosen, live or simulated) against a runaway Culture leader once its
/// Culture pressure hits 60% with at least 15 visiting tourists, unless it is
/// actively sieging or holding one of our cities.
const LARGE_NOBARB_KEEP_WAR_PRESSURE: i32 = 60;
const LARGE_NOBARB_KEEP_WAR_TOURISTS: i64 = 15;

impl AdvancedAi {
    /// Whether we are a rival in a live game and `rival` is a person who runs away
    /// with it: they know more than anybody else, us included. Never in a duel or
    /// among teams, nor while a crusade of our table can still win: it decides the
    /// game, and the wars delayed it by a turn.
    fn a_person_runs_away(&self, g: &Game, pid: usize, rival: usize) -> bool {
        self.plays_planning_rules()
            && g.is_human_seat(rival)
            && !g.is_human_seat(pid)
            && g.has_met(pid, rival)
            && self.plays_as_a_live_seat(g, pid)
            && Self::rivals_without_teams(g, pid).is_some_and(|rivals| rivals > 1)
            && Self::knows(g, rival) >= PERSON_RUNS_FROM
            && Self::knows_most(g, rival)
            && !self.a_crusade_decides_it(g, pid, rival)
    }

    /// Whether one of our table plays for Religion and can still win that way: a
    /// computer rival has a religion, and `person` is not the only one left whom it
    /// has not converted. Whoever holds out that long has stopped the crusade.
    fn a_crusade_decides_it(&self, g: &Game, pid: usize, person: usize) -> bool {
        if !self.races_dealt(g).contains(&Some(VictoryTarget::Religion)) {
            return false;
        }
        let mut founders = Self::other_majors(g, person)
            .filter(|&other| !g.is_human_seat(other) && g.players[other].religion.is_some())
            .peekable();
        if founders.peek().is_none() {
            // A live board puts the religion of a founder we have not met on any
            // free seat, the person's too. Until we know everybody, there may be one.
            return !Self::other_majors(g, pid).all(|other| g.has_met(pid, other));
        }
        !founders.any(|founder| Self::we_are_the_last_holdout(g, person, founder))
    }

    /// Whether `rival` is answered as soon as it leads the Culture race, however
    /// ordinary its lead. Not by one free seat to another. A game with a person in
    /// it announces no line-up, and every computer seat there is a free one: the
    /// person is answered and nobody else.
    pub(super) fn answers_an_ordinary_leader(&self, g: &Game, pid: usize, rival: usize) -> bool {
        let is_free = |seat: usize| self.line_up.get(seat) == Some(&SeatPlan::Free);
        self.plays_planning_rules()
            && if self.line_up.is_empty() {
                g.is_human_seat(rival)
            } else {
                !(is_free(pid) && is_free(rival))
            }
    }

    /// Whether `rival`'s Culture race is one we answer: it runs away with it, or
    /// leads it and is no free seat beside ours, or has more bonuses
    /// than we have and a third civilization without them is there to cut it off
    /// too. Teams are left out: a teammate may be the one that answers it. So are
    /// duels, where nobody else is there.
    fn answers_the_culture_race_of(&self, g: &Game, pid: usize, rival: usize) -> bool {
        self.adaptive_early_victory
            && g.victory_conditions.culture
            && rival != pid
            && g.players[rival].alive
            && g.players[rival].is_major()
            && g.has_met(pid, rival)
            && !self.converts_a_person(g, pid, rival)
            && Self::rivals_without_teams(g, pid).is_some_and(|rivals| rivals > 1)
            && (!self.plays_as_a_live_seat(g, pid) || self.a_person_runs_away(g, pid, rival))
            && ((!self.large_no_barbarians_planning_game(g)
                && Self::has_more_bonuses(g, pid, rival)
                && Self::another_is_no_stronger(g, pid, rival))
                || Self::leads_the_culture_race(g, rival)
                    && (self.answers_an_ordinary_leader(g, pid, rival)
                        || self.science_seat_among_three(g, pid)
                        || Self::knows_most(g, rival)))
    }

    /// Whether we play for Religion with a faith of our own and `rival` is a person: we
    /// open no war over their race and may be their friend, so that our Missionaries
    /// reach their cities.
    pub(super) fn converts_a_person(&self, g: &Game, pid: usize, rival: usize) -> bool {
        self.plays_planning_rules()
            && self.victory_target == Some(VictoryTarget::Religion)
            && g.victory_conditions.religious
            && g.players[pid].religion.is_some()
            && g.is_human_seat(rival)
            && !g.is_human_seat(pid)
            && !self.plays_as_a_live_seat(g, pid)
    }

    /// Whether we play for Science among three, where the leader of the Culture
    /// race is fought even when it is an ordinary one. With four that gained too
    /// little to tell from chance, and with six it made the tournament's games 3%
    /// dearer and won an assigned Science seat nothing.
    fn science_seat_among_three(&self, g: &Game, pid: usize) -> bool {
        self.victory_target == Some(VictoryTarget::Science)
            && Self::rivals_without_teams(g, pid) == Some(2)
    }

    /// Percent of the way to a Culture Victory: its visitors against the most
    /// any other civilization keeps at home.
    fn culture_race_percent(g: &Game, runner: usize) -> i64 {
        // World Rankings includes the defense of unmet players. Its target
        // is one visitor above the domestic count used for these thresholds.
        let at_home = g
            .observed_culture_target(runner)
            .map(|target| target - 1)
            .unwrap_or_else(|| {
                Self::other_majors(g, runner)
                    .map(|other| g.domestic_tourists(other))
                    .max()
                    .unwrap_or(0)
            })
            .max(1);
        100 * g.foreign_tourists(runner) / at_home
    }

    /// Technologies and civics together. Both counts are public.
    fn knows(g: &Game, pid: usize) -> usize {
        let seen = g.observed_public_empire_stats.get(&pid);
        let techs = seen.and_then(|stats| stats.techs);
        let civics = seen.and_then(|stats| stats.civics);
        techs.unwrap_or(g.players[pid].techs.len()) + civics.unwrap_or(g.players[pid].civics.len())
    }

    /// Whether the Culture race of `rival` is under way and nobody's is further.
    pub(super) fn leads_the_culture_race(g: &Game, rival: usize) -> bool {
        if g.foreign_tourists(rival) < WAR_AT_VISITORS {
            return false;
        }
        let percent = Self::culture_race_percent(g, rival);
        percent >= LEADER_AT_PERCENT
            && Self::other_majors(g, rival)
                .all(|other| percent >= Self::culture_race_percent(g, other))
    }

    /// Whether `rival` knows more than anybody else, ours included: with the lead
    /// in the Culture race, that is running away with it.
    pub(super) fn knows_most(g: &Game, rival: usize) -> bool {
        Self::other_majors(g, rival).all(|other| {
            100 * Self::knows(g, rival) >= RUNAWAY_KNOWS_PERCENT * Self::knows(g, other)
        })
    }

    fn other_majors(g: &Game, rival: usize) -> impl Iterator<Item = usize> + '_ {
        g.players
            .iter()
            .filter(move |other| other.alive && other.is_major() && other.id != rival)
            .map(|other| other.id)
    }

    /// An exceptional domestic lead and actual visitors together give
    /// the other seats time to compete for Writers. The war threshold
    /// alone leaves too few turns for a district and its Amphitheater.
    /// Compare only met opponents and answer the same leaders as the
    /// pact rule. A pair of free seats still leave each other alone.
    pub(super) fn needs_theater_chain(&self, g: &Game, pid: usize) -> bool {
        if self.active_victory_target(g) == Some(VictoryTarget::Culture) {
            return true;
        }
        if !self.adaptive_early_victory || !self.plays_culture_free_for_all(g, pid) {
            return false;
        }
        let _memo = g.query_memo();
        let mut leader = pid;
        let mut most = g.domestic_tourists(pid);
        let mut next = 0;
        for rival in Self::other_majors(g, pid).filter(|&rival| g.has_met(pid, rival)) {
            let home = g.domestic_tourists(rival);
            if home > most {
                next = most;
                most = home;
                leader = rival;
            } else {
                next = next.max(home);
            }
        }
        if leader == pid
            || most < THEATERS_AT_HOME
            || 100 * most < THEATERS_AT_PERCENT * next
            || !self.answers_an_ordinary_leader(g, pid, leader)
            || self.converts_a_person(g, pid, leader)
        {
            return false;
        }
        let visitors = g.foreign_tourists(leader);
        // When the lead is already this large, the first visitor is
        // enough. Otherwise wait for a tenth of the visible race.
        visitors > 0
            && (most >= 2 * next
                || (visitors >= WAR_AT_VISITORS && 100 * visitors >= LEADER_AT_PERCENT * next))
    }

    /// A long trade commitment can outlast the race even while World
    /// Rankings has no finish date. Canada sent a Trader to Egypt on turn
    /// 88 of Deity 030424Z at 6/49 visitors, 160 domestic and 268 Tourism.
    /// The route was still running when Egypt won on turn 111.
    ///
    /// A double domestic lead with visitors already arriving, or a
    /// dominant BBG Tourism rate, warrants caution with long commitments.
    /// Neither changes the war clock.
    pub(super) fn runaway_culture_trade_threat(&self, g: &Game, pid: usize, rival: usize) -> bool {
        if !self.culture_reads_the_engine_clock
            || !self.plays_planning_rules()
            || !g.victory_conditions.culture
            || g.world_era < EARLY_CULTURE_ERA
            || rival == pid
            || !g.players[rival].alive
            || !g.players[rival].is_major()
            || g.shares_the_win(pid, rival)
            || !g.has_met(pid, rival)
        {
            return false;
        }
        let Some(required) = g.observed_culture_target(rival) else {
            return false;
        };
        let bar = required - 1;
        if bar < super::culture_strategy::CULTURE_THREAT_MIN_TOURISTS
            || g.culture_turns_to_victory(rival).is_none()
        {
            return false;
        }
        let Some(&tourism) = g.observed_tourism_per_turn.get(&rival) else {
            return false;
        };
        let visitors = g.foreign_tourists(rival);
        (visitors >= EARLY_CULTURE_TOURISTS
            && 100 * visitors >= i64::from(EARLY_CULTURE_PRESSURE) * required
            && g.domestic_tourists(rival) >= 2 * bar
            && tourism >= TOURISM_LEADER_FLOOR)
            || self.bbg_tourism_lead(g, pid, rival, bar, tourism)
    }

    /// Series 5 Game 15, turn 82. Rome allied with Sweden at 0/47
    /// visitors. Sweden already led 49 to 46 at home and produced 106
    /// Tourism against the next known 46. The alliance still held when
    /// World Rankings first projected a finish on turn 101.
    fn bbg_tourism_lead(&self, g: &Game, pid: usize, rival: usize, bar: i64, tourism: f64) -> bool {
        if !g.base_ruleset.uses_bbg()
            || tourism < 2.0 * TOURISM_LEADER_FLOOR
            || !self.large_no_barbarians_planning_game(g)
            || g.observed_public_empire_stats
                .get(&rival)
                .and_then(|stats| stats.domestic_tourists)
                .is_none_or(|domestic| domestic <= bar as usize)
        {
            return false;
        }
        // Compare at least a six-player field, including the deciding
        // seat and the leader. A missing reading cannot count as zero.
        let mut peers = 0;
        for other in Self::other_majors(g, rival).filter(|&other| g.has_met(pid, other)) {
            let Some(&rate) = g.observed_tourism_per_turn.get(&other) else {
                return false;
            };
            if tourism < 2.0 * rate {
                return false;
            }
            peers += 1;
        }
        peers >= 5
    }

    pub(super) fn early_bbg_culture_pact_threat(&self, g: &Game, pid: usize, rival: usize) -> bool {
        self.large_no_barbarians_planning_game(g)
            && g.base_ruleset.uses_bbg()
            && g.world_era >= EARLY_CULTURE_ERA
            && g.foreign_tourists(rival) >= EARLY_CULTURE_TOURISTS
            && self.is_culture_threat_at(g, pid, rival, EARLY_CULTURE_PRESSURE)
    }

    /// Withhold a pact from a rival whose race CIVVIS is answering.
    /// An alliance also grants Open Borders for its full term.
    pub(super) fn culture_leader_bars_pact(&self, g: &Game, pid: usize, rival: usize) -> bool {
        self.a_person_runs_away(g, pid, rival)
            || self.space_race_bars_pact(g, pid, rival)
            || (g.foreign_tourists(rival) > 0 && self.answers_the_culture_race_of(g, pid, rival))
            || (g.base_ruleset.uses_bbg() && self.is_culture_open_borders_threat(g, pid, rival))
            || self.early_bbg_culture_pact_threat(g, pid, rival)
            || self.runaway_culture_trade_threat(g, pid, rival)
    }

    /// Withhold a friendship with nothing else in it from `rival`.
    ///
    /// Tourism is no reason at the filmed table of ten. An alliance opens the
    /// borders and a route crosses them, and both bring the leader tourists
    /// ([`Self::culture_leader_bars_pact`] withholds them as before). A
    /// friendship brings none and forbids the war. In the 18 filmed Series 5
    /// games to Game 17 a rival read Friendly that our seat refused was a friend
    /// or ally 15 turns later in 7% of 108 rival-turns and at war with us in
    /// 24%, one that was not refused in 41% and 14% of 1,147. The refusal keeps
    /// open a war on the leader that no seat of ours declared in those games.
    pub(super) fn culture_leader_bars_friendship(
        &self,
        g: &Game,
        pid: usize,
        rival: usize,
    ) -> bool {
        if !self.large_no_barbarians_planning_game(g) {
            return self.culture_leader_bars_pact(g, pid, rival);
        }
        if super::exp_wave1::exp_on(super::exp_wave1::CDEF_WAR)
            && g.base_ruleset.uses_bbg()
            && g.victory_conditions.culture
            && self.deny_leaders
            && rival != pid
            && g.players[rival].alive
            && g.players[rival].is_major()
            && !g.same_team(pid, rival)
            && g.has_met(pid, rival)
            && !self.embargo_costs_religious_access(g, pid, rival)
            && (self.active_victory_target(g) != Some(VictoryTarget::Culture)
                || self.rival_culture_progress(g, rival) > self.rival_culture_progress(g, pid))
            && g.foreign_tourists(rival) >= 10
            && self.rival_culture_progress(g, rival) >= 30
            && (self.culture_embargo_unlocated_or_blocked(g, pid, rival)
                || Self::culture_embargo_far_across_map(g, pid, rival))
        {
            return true;
        }
        self.culture_leader_war == Some(rival)
            || self.a_person_runs_away(g, pid, rival)
            || self.space_race_bars_pact(g, pid, rival)
    }

    /// Percent of the way to a Culture Victory, for a rival far enough along to
    /// be at war with us over it.
    pub(super) fn culture_leader_race(&self, g: &Game, pid: usize, rival: usize) -> Option<i64> {
        if g.foreign_tourists(rival) < WAR_AT_VISITORS
            || !self.answers_the_culture_race_of(g, pid, rival)
        {
            return None;
        }
        let percent = Self::culture_race_percent(g, rival);
        (percent >= WAR_AT_PERCENT).then_some(percent)
    }

    /// Declare the war, or denounce first where no war is legal yet. `true` when
    /// either was done: it is the turn's one declaration.
    pub(super) fn culture_leader_war_opening(&mut self, g: &mut Game, pid: usize) -> bool {
        // A person on the way to space comes first (`a_person_nears_space.rs`).
        let mut leaders: Vec<(bool, i64, usize)> = (0..g.players.len())
            .filter(|&rival| !g.is_at_war(pid, rival))
            .filter_map(|rival| {
                let space = self.space_race_to_fight(g, pid, rival);
                let percent = space.or_else(|| self.culture_leader_race(g, pid, rival))?;
                Some((space.is_some(), percent, rival))
            })
            .filter(|&(_, _, rival)| self.campaign_target_legal(g, pid, rival))
            .collect();
        leaders.sort_by_shared(|a, b| (b.0, b.1).cmp(&(a.0, a.1)).then(a.2.cmp(&b.2)));
        for (space, percent, rival) in leaders {
            let race = if space { "Science" } else { "Culture" };
            let Some(opening) = self.faith_war_opening(g, pid, rival) else {
                let why = format!("its {race} race is {percent}% run; a Formal War follows");
                if self.denounce_the_race_leader(g, pid, rival, race, &why) {
                    return true;
                }
                continue;
            };
            if g.apply(pid, &opening).is_err() {
                continue;
            }
            self.culture_leader_war = Some(rival);
            let why = if space {
                "and nobody knows more technologies; the war ends its trade routes and pacts with us"
            } else {
                "and it has more bonuses than we do, knows more than anybody else or would finish \
                 before our Science Victory; the war ends its Open Borders and its trade routes \
                 with us, which bring it our tourists"
            };
            think!(self.journal(), Military, Strategy,
                   "Going to war with {} over its {race} race", g.players[rival].civ;
                   "it is {percent}% run, {why}; no siege is sent");
            return true;
        }
        false
    }

    fn denounce_the_race_leader(
        &self,
        g: &mut Game,
        pid: usize,
        rival: usize,
        race: &str,
        why: &str,
    ) -> bool {
        let denounced = g
            .legal_actions_within(pid, ActionFamilies::DIPLOMACY)
            .into_iter()
            .find(|action| matches!(action, Action::Denounce { player } if *player == rival))
            .is_some_and(|denounce| g.apply(pid, &denounce).is_ok());
        if denounced {
            think!(self.journal(), Military, Strategy,
                   "Denouncing {} before the war over its {race} race", g.players[rival].civ;
                   "{why}");
        }
        denounced
    }

    /// Forget the war once it is over, however the peace was made.
    pub(super) fn culture_leader_war_track(&mut self, g: &Game, pid: usize) {
        self.culture_leader_war = self
            .culture_leader_war
            .filter(|&rival| g.is_at_war(pid, rival));
    }

    /// The rival of a war opened here that is still running. It is no front:
    /// no siege belongs to it.
    pub(super) fn culture_leader_at_war(&self, g: &Game, pid: usize) -> Option<usize> {
        self.culture_leader_war
            .filter(|&rival| g.is_at_war(pid, rival))
    }

    /// Whether `rival` currently holds one of our original cities or has a
    /// visible military unit pressing a damaged city of ours. Used to allow
    /// survival peace even against a runaway Culture leader.
    fn rival_actively_sieges_us(g: &Game, pid: usize, rival: usize) -> bool {
        if g.cities
            .values()
            .any(|city| city.owner == rival && city.original_owner == pid)
        {
            return true;
        }
        let visible = g.player_vision_frame(pid);
        let damaged_homes: Vec<Pos> = g
            .player_city_ids(pid)
            .into_iter()
            .filter_map(|cid| {
                let city = &g.cities[&cid];
                let max_wall = g.city_max_wall_hp(city);
                let damaged = city.hp < 200 || (max_wall > 0 && city.wall_hp < max_wall);
                damaged.then_some(city.pos)
            })
            .collect();
        if damaged_homes.is_empty() {
            return false;
        }
        g.units.values().any(|unit| {
            unit.owner == rival
                && g.sees(&visible, unit.pos)
                && g.unit_visible_to(unit.id, pid)
                && g.rules
                    .units
                    .get(unit.kind)
                    .is_some_and(|spec| spec.class == "military")
                && damaged_homes
                    .iter()
                    .any(|home| g.wdist(*home, unit.pos) <= 4)
        })
    }

    /// Whether an active war (chosen or unchosen, including on live seats)
    /// against a runaway Culture leader on a large No-Barbarians planning board
    /// is kept so we never hand Open Borders and Trade Routes back before their
    /// Culture finish.
    fn large_nobarb_culture_runaway_war_kept(&self, g: &Game, pid: usize, rival: usize) -> bool {
        if !self.large_no_barbarians_planning_game(g)
            || !self.deny_leaders
            || !g.victory_conditions.culture
            || rival == pid
            || !g.players[rival].alive
            || !g.players[rival].is_major()
            || g.same_team(pid, rival)
            || !g.is_at_war(pid, rival)
        {
            return false;
        }
        let (min_tourists, min_pressure) = if super::exp_wave1::exp_on(super::exp_wave1::CDEF_WAR)
            && g.base_ruleset.uses_bbg()
        {
            (12, 40)
        } else {
            (LARGE_NOBARB_KEEP_WAR_TOURISTS, LARGE_NOBARB_KEEP_WAR_PRESSURE)
        };
        if g.foreign_tourists(rival) < min_tourists {
            return false;
        }
        let progress = self.rival_culture_progress(g, rival);
        if progress < min_pressure {
            return false;
        }
        if self.active_victory_target(g) == Some(VictoryTarget::Culture)
            && progress <= self.rival_culture_progress(g, pid)
        {
            return false;
        }
        !Self::rival_actively_sieges_us(g, pid, rival)
    }

    /// Whether we make no peace with `rival`: the war was opened here and its
    /// race still stands that far along, whether or not it still knows the most,
    /// or (on large No-Barbarians planning boards) any active war against a
    /// runaway Culture leader that is not actively sieging our cities.
    pub(super) fn culture_leader_war_is_kept(&self, g: &Game, pid: usize, rival: usize) -> bool {
        (self.culture_leader_at_war(g, pid) == Some(rival)
            && (self.space_race_to_fight(g, pid, rival).is_some()
                || Self::culture_race_percent(g, rival) >= WAR_AT_PERCENT))
            || self.large_nobarb_culture_runaway_war_kept(g, pid, rival)
    }
}

#[cfg(test)]
mod tests;
