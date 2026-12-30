//! Victory: which victories are open, how close each player is, and who
//! has won.
//!
//! `effective_victory_conditions`, `victory_eligible` and
//! `victory_lane_open` say which victories this game can be won by.
//! `score_parts`, the science-victory points, `culture_turns_to_victory`,
//! `victory_races` and `leading_victory_lanes` measure the
//! races. `victory_label` names them, and `set_winner` ends the game.
//!
//! How a game ends: `check_elimination` and `check_domination` after a
//! unit or city is lost (`on_unit_lost`), the turn limit
//! (`turn_limit`, `finish_at_turn_limit`, `reported_turn`), draws
//! (`is_draw`, `declare_draw`), playing on past a victory (`play_on`,
//! `play_on_blocks`, `played_on`), the victories a win needs
//! (`effective_required_victories`), and `crown`. These moved verbatim out
//! of the main `impl Game` block in `game.rs` later the same day.
//!
//! Moved verbatim out of the main `impl Game` block in `game.rs`
//! (2026-11-05). Methods the rest of `game` calls are `pub(super)`; public
//! methods stay public; the code is otherwise unchanged.

use super::*;

impl Game {
    /// Score by category: civics, cities, districts and buildings, Population,
    /// Great People, religion, technologies, wonders, Era Score.
    pub fn score_parts(&self, pid: usize) -> [i64; 9] {
        let [buildings, followers, era, civics, cities, districts, pop, people, beliefs, techs, wonders] =
            self.score_lines(pid);
        [
            civics,
            cities,
            districts + buildings,
            pop,
            people,
            beliefs + followers,
            techs,
            wonders,
            era,
        ]
    }

    /// The lines of the score (`ScoringLineItems`), highest `TieBreakerPriority`
    /// first: buildings 1030, foreign cities of its religion 1020, Era Score
    /// 1010, civics 100, cities 90, districts 80, Population 70, Great People 60,
    /// beliefs 50, technologies 40, wonders 30. BBG 7.5.1 changes eight
    /// multipliers and leaves that order intact (sql/Base/base.sql:28–38,
    /// sql/XP1/Other_XP1_or_XP2.sql:300). Its zero affects only the score
    /// line. The player still banks Era Score for age thresholds.
    pub(crate) fn score_lines(&self, pid: usize) -> [i64; 11] {
        if self.is_arena() {
            // On an arena a side's standing *is* its army. Keep a health-
            // weighted material score for observations, odds, and reports;
            // the battle deadline itself is a draw and never crowns this
            // material leader.
            let mut weight = 0.0;
            let mut standing = 0;
            for unit in self.units.values().filter(|unit| unit.owner == pid) {
                weight += self.rules.units[unit.kind].strength * f64::from(unit.hp) / 100.0;
                standing += 1;
            }
            let mut lines = [0; 11];
            (lines[0], lines[1]) = (weight.round() as i64, standing);
            return lines;
        }
        let p = &self.players[pid];
        let mut city_count = 0_i64;
        let mut districts = 0_i64;
        let mut buildings = 0_i64;
        let mut pop = 0_i64;
        let mut wonders = 0_i64;
        self.cities.with_ids_for_owner(pid, |cids| {
            city_count = cids.len() as i64;
            for &cid in cids {
                let c = &self.cities[&cid];
                districts += self.city_district_score(c);
                buildings += Self::city_building_score(c);
                pop += c.pop as i64;
                wonders += c.wonders.len() as i64;
            }
        });
        let (beliefs, followers) = match p.religion.as_deref() {
            Some(faith) => {
                let followers = self
                    .cities
                    .values()
                    .filter(|c| {
                        c.owner != pid
                            && !c.pressure.is_empty()
                            && self.city_religion(c) == Some(faith)
                    })
                    .count() as i64;
                // `LINE_ITEM_RELIGION`: 5 for every belief of the religion. In
                // 92 live turns that added one the host's score rose a median
                // 6, against 1 in 12,608 turns that did not.
                (5 * self.religion_belief_count(pid) as i64, followers)
            }
            None => (0, 0),
        };
        // Future Tech and Future Civic "can be completed multiple times,
        // increasing your points towards the Score Victory".
        let repeats = |node: &str| {
            p.counters
                .get(&format!("tree_completions:{node}"))
                .map_or(0, |&completions| (completions - 1).max(0))
        };
        let weight = |stock: i64, bbg: i64| {
            if self.base_ruleset.uses_bbg() {
                bbg
            } else {
                stock
            }
        };
        [
            buildings,
            weight(2, 1) * followers,
            weight(1, 0) * p.era_score,
            weight(3, 4) * (p.civics.len() as i64 + repeats("future_civic")),
            weight(5, 2) * city_count,
            districts,
            weight(1, 2) * pop,
            weight(5, 3) * p.great_people.len() as i64,
            beliefs,
            weight(2, 3) * (p.techs.len() as i64 + repeats("future_tech")),
            weight(15, 4) * wonders,
        ]
    }

    /// What one `district` scores. One that takes a population slot scores 2.
    /// A unique one scores 2 more if the district it replaces takes a slot. So
    /// an Aqueduct, a Dam, a Canal, a Spaceport, a Neighborhood and a Bath
    /// score nothing and a Thành 2 (docs/FIDELITY.md, "What a district
    /// scores").
    pub(crate) fn district_score(&self, district: Name) -> i64 {
        let slot = |name: Name| match self.rules.districts.get(name) {
            Some(spec) if spec.specialty => 2,
            _ => 0,
        };
        let replaced = self
            .rules
            .districts
            .get(district)
            .filter(|spec| spec.unique_to.is_some())
            .and_then(|spec| spec.replaces);
        slot(district) + replaced.map_or(0, slot)
    }

    /// What the districts of `city` score.
    pub(crate) fn city_district_score(&self, city: &City) -> i64 {
        city.districts
            .keys()
            .map(|district| self.district_score(*district))
            .sum()
    }

    /// What the buildings of `city` score: 1 each, and a wonder is a building
    /// besides the 15 it scores as a wonder.
    pub(crate) fn city_building_score(city: &City) -> i64 {
        (city.buildings.len() + city.wonders.len()) as i64
    }

    /// The exact Science Victory Points the host reports for `pid`, or the
    /// native game's simulated expedition distance when this is not a live
    /// mirror (or an older control mod did not carry the reading yet).
    pub fn science_victory_points(&self, pid: usize) -> f64 {
        self.observed_public_empire_stats
            .get(&pid)
            .and_then(|stats| stats.science_victory_points)
            .filter(|points| points.is_finite() && *points >= 0.0)
            .unwrap_or(self.players[pid].exoplanet_distance)
    }

    /// The expedition's whole trip at this game's speed, when no host has
    /// said otherwise. Rounded because the host's total is a whole number
    /// and Quick's 33.5 cannot be one.
    pub fn exoplanet_destination(&self) -> f64 {
        self.game_speed.scale(EXOPLANET_DESTINATION).round()
    }

    /// The Science Victory Points required in this game: the total a
    /// mirrored host reports, otherwise this game's speed-scaled trip.
    pub fn science_victory_points_needed(&self, pid: usize) -> f64 {
        self.observed_public_empire_stats
            .get(&pid)
            .and_then(|stats| stats.science_victory_points_needed)
            .filter(|points| points.is_finite() && *points > 0.0)
            .unwrap_or_else(|| self.exoplanet_destination())
    }

    /// Science-victory movement per turn. A live host's World Rankings value
    /// wins here so Lagrange and Terrestrial Laser Stations reflect their
    /// actual current effect; native and older-mod boards use the model.
    pub fn exoplanet_speed(&self, pid: usize) -> f64 {
        if !self.players[pid]
            .science_projects
            .contains("exoplanet_expedition")
        {
            return 0.0;
        }
        self.observed_public_empire_stats
            .get(&pid)
            .and_then(|stats| stats.science_victory_points_per_turn)
            .filter(|speed| speed.is_finite() && *speed >= 0.0)
            .unwrap_or_else(|| self.modeled_exoplanet_speed(pid, self.turn))
    }

    /// The religion `pid` founded, or else the one more than half its cities
    /// follow. Most rules that speak of a player's religion mean this one
    /// (`docs/FIDELITY.md`, "Which religion is a player's").
    pub(crate) fn religion_or_majority_of(&self, pid: usize) -> Option<&str> {
        self.players[pid]
            .religion
            .as_deref()
            .or_else(|| self.majority_religion_of(pid))
    }

    /// The religion of Warrior Monks that `pid` gets at `pos`: the city's, or else
    /// the one founded, or else the one of most of the empire. Without any there
    /// are none to get.
    pub(crate) fn faith_of_new_monks(&self, pid: usize, pos: Pos) -> Option<&str> {
        self.city_at(pos)
            .and_then(|city| self.city_religion(&self.cities[&city]))
            .or_else(|| self.religion_or_majority_of(pid))
    }

    /// Whether this board may hold only part of `pid`'s empire: it has a public
    /// record of it, and `pid` is not the simulated seat whose own view this is
    /// (that one holds all of its own cities as they are).
    pub(crate) fn knows_only_the_public_record_of(&self, pid: usize) -> bool {
        let own_view = self.observed_by == Some(pid) && self.host_observed.is_empty();
        !own_view && self.observed_public_empire_stats.contains_key(&pid)
    }

    /// The religion a majority of `pid`'s cities follow — the shipped test for
    /// a civilization being converted (`GetReligionInMajorityOfCities`,
    /// WorldRankings.lua:2049): the host's answer where the mirror recorded
    /// one. A native empire with no observed verdict stays unknown; complete
    /// simulator boards use `following * 2 > cities`. `None` when no majority
    /// can be established.
    pub fn majority_religion_of(&self, pid: usize) -> Option<&str> {
        if let Some(observed) = self.observed_majority_religion.get(&pid) {
            return Some(observed.as_str());
        }
        // A native city's last observed religion may be stale, and its city
        // list may cover only part of the empire. Missing host majority data
        // cannot establish conversion from that subset. The mirror supplies
        // our own majority from its complete current owned-city export.
        if self.knows_only_the_public_record_of(pid) {
            return None;
        }
        self.cities.with_ids_for_owner(pid, |cids| {
            let total = cids.len();
            if total == 0 {
                return None;
            }
            let mut stack: [(&str, usize); 8] = [("", 0); 8];
            let mut stack_len = 0usize;
            let mut overflow: Vec<(&str, usize)> = Vec::new();
            for &cid in cids {
                let city = &self.cities[&cid];
                if city.pressure.is_empty() {
                    continue;
                }
                let Some(religion) = self.city_religion(city) else {
                    continue;
                };
                if let Some(slot) = stack[..stack_len].iter_mut().find(|(r, _)| *r == religion) {
                    slot.1 += 1;
                    if slot.1 * 2 > total {
                        return Some(religion);
                    }
                } else if stack_len < stack.len() {
                    stack[stack_len] = (religion, 1);
                    stack_len += 1;
                    if 2 > total {
                        return Some(religion);
                    }
                } else if let Some(slot) = overflow.iter_mut().find(|(r, _)| *r == religion) {
                    slot.1 += 1;
                    if slot.1 * 2 > total {
                        return Some(religion);
                    }
                } else {
                    overflow.push((religion, 1));
                    if 2 > total {
                        return Some(religion);
                    }
                }
            }
            None
        })
    }

    /// Whether `pid` counts as converted to `religion` for the Religious
    /// Victory: a majority of its cities follow it. See
    /// [`Self::majority_religion_of`] for where the answer comes from.
    pub fn civ_follows_religion(&self, pid: usize, religion: &str) -> bool {
        self.majority_religion_of(pid) == Some(religion)
    }

    /// The public Religious Victory tally on a native solo seat. Team
    /// victory uses a union of team religions, not a single founder's count.
    pub(crate) fn religious_conversion_from_host(&self, pid: usize) -> Option<(usize, usize)> {
        if self.players.get(pid)?.team.is_some() {
            return None;
        }
        let [converted, total] = self
            .observed_public_empire_stats
            .get(&pid)?
            .religious_conversion?;
        (total > 0 && converted <= total).then_some((converted, total))
    }

    /// Cities anywhere following `pid`'s religion — the religion lane's own
    /// number on the shipped World Rankings overview
    /// (`GetNumCitiesFollowingReligion`, WorldRankings.lua:44): the host's
    /// count where the mirror recorded one, since it covers cities the seat
    /// has never seen, else the board's.
    pub fn cities_following_religion(&self, pid: usize) -> usize {
        if let Some(observed) = self
            .observed_public_empire_stats
            .get(&pid)
            .and_then(|stats| stats.cities_following_religion)
        {
            return observed;
        }
        let Some(religion) = self
            .players
            .get(pid)
            .and_then(|player| player.religion.as_deref())
        else {
            return 0;
        };
        self.cities
            .values()
            .filter(|city| self.city_religion(city) == Some(religion))
            .count()
    }

    /// World Rankings' exact visitor target is public even before full contact.
    pub(crate) fn observed_culture_target(&self, pid: usize) -> Option<i64> {
        self.observed_public_empire_stats
            .get(&pid)
            .and_then(|stats| stats.culture_tourists_required)
            .filter(|target| *target > 0)
    }

    /// The visiting tourists `pid` needs for a Culture Victory: the host's or
    /// the view's own number, else one more than the most any living major
    /// outside its team keeps at home on this board.
    pub(crate) fn culture_visitors_needed(&self, pid: usize) -> i64 {
        self.observed_culture_target(pid).unwrap_or_else(|| {
            1 + self
                .players
                .iter()
                .filter(|other| {
                    other.is_major()
                        && other.alive
                        && other.id != pid
                        && !self.same_team(pid, other.id)
                })
                .map(|other| self.domestic_tourists(other.id))
                .max()
                .unwrap_or(0)
        })
    }

    /// The host's own turns until `pid` wins on Culture, when observed: see
    /// `ObservedPublicEmpireStats::culture_turns_to_victory`. A native game
    /// has none.
    pub fn culture_turns_to_victory(&self, pid: usize) -> Option<f64> {
        self.observed_public_empire_stats
            .get(&pid)
            .and_then(|stats| stats.culture_turns_to_victory)
    }

    /// How far each civilization has come along every victory race, as a
    /// percentage of what that race requires.
    ///
    /// This is the one implementation: `obs.rs` formats it for the victory
    /// tracker and the AI reads it to decide who is worth fighting. Keeping two
    /// copies of "how close is this player to winning" is how a HUD and an AI
    /// end up disagreeing about who is about to win the game.
    pub fn victory_races(&self, pid: usize, leading_score: i64) -> VictoryRaces {
        let player = &self.players[pid];
        let all_majors: Vec<usize> = self
            .players
            .iter()
            .filter(|candidate| candidate.is_major())
            .map(|candidate| candidate.id)
            .collect();
        let living_majors: Vec<usize> = all_majors
            .iter()
            .copied()
            .filter(|candidate| self.players[*candidate].alive)
            .collect();

        let launches = self.rules.space_race();
        let completed_projects = launches
            .iter()
            .filter(|project| player.science_projects.contains(**project))
            .count();
        let exoplanet_distance = self.science_victory_points(pid);
        let exoplanet_distance_target = self.science_victory_points_needed(pid);
        let exoplanet_speed = self.exoplanet_speed(pid);
        let science = if player.science_projects.contains("exoplanet_expedition") {
            75.0 + 25.0 * exoplanet_distance / exoplanet_distance_target
        } else {
            match completed_projects {
                0 => 0.0,
                1 => 25.0,
                2 => 45.0,
                3 => 65.0,
                // Two parts of a colony on Mars that wins with the third.
                _ => 80.0,
            }
        }
        .clamp(0.0, 100.0);

        let culture_target = self.culture_visitors_needed(pid);
        let rival_domestic = culture_target - 1;
        let leading_domestic = all_majors
            .iter()
            .map(|candidate| self.domestic_tourists(*candidate))
            .max()
            .unwrap_or(0);
        let foreign_tourists = self.foreign_tourists(pid);
        let culture = if culture_target > 0 {
            100.0 * foreign_tourists as f64 / culture_target as f64
        } else {
            0.0
        }
        .clamp(0.0, 100.0);

        // A civilization is converted when a majority of its cities follow
        // the religion. `civ_follows_religion` asks the host's own majority
        // answer where the mirror recorded one — a rival's unseen cities
        // count there and cannot on the board — and the board's cities
        // otherwise, by the same `following * 2 > cities` rule as before.
        let (converted_civs, religious_target) =
            self.religious_conversion_from_host(pid).unwrap_or_else(|| {
                let team_religions = self
                    .team_members(pid)
                    .into_iter()
                    .filter_map(|member| self.players[member].religion.as_deref())
                    .collect::<Vec<_>>();
                let mut converted = 0;
                let mut total = 0;
                for &other in &living_majors {
                    // A team wins once every rival is converted. `same_team`
                    // is false of a seat and itself, so without the first
                    // test a team of four with four rivals was "of 5".
                    if player.team.is_some() && (other == pid || self.same_team(pid, other)) {
                        continue;
                    }
                    total += 1;
                    if team_religions
                        .iter()
                        .any(|religion| self.civ_follows_religion(other, religion))
                    {
                        converted += 1;
                    }
                }
                (converted, total)
            });
        let religious = if religious_target > 0 {
            100.0 * converted_civs as f64 / religious_target as f64
        } else {
            0.0
        };

        let capital_target = all_majors.len();
        // Each major's first capital, by one walk of the cities rather than a
        // walk per major: `find` over id-ordered cities keeps the lowest id,
        // and so does the first entry for an owner here.
        let mut first_capitals: BTreeMap<usize, &City> = BTreeMap::new();
        for city in self.cities.values().filter(|city| city.is_capital) {
            first_capitals.entry(city.original_owner).or_insert(city);
        }
        // Counted as `holds_every_original_capital` reads them: a Capital held
        // by anyone of the team counts, and one a rival took from another
        // rival does not.
        let ours = |seat: usize| seat == pid || self.same_team(pid, seat);
        let controlled_capitals = all_majors
            .iter()
            .filter(|original_owner| {
                first_capitals.get(*original_owner).copied().map_or(
                    **original_owner == pid || !self.players[**original_owner].alive,
                    |capital| ours(capital.owner),
                )
            })
            .count();
        let domination = if capital_target > 0 {
            100.0 * controlled_capitals as f64 / capital_target as f64
        } else {
            0.0
        };

        let diplomatic_points = player.dvp.max(0);
        let diplomatic = (100.0 * diplomatic_points as f64
            / DIPLOMATIC_VICTORY_POINTS.max(1) as f64)
            .clamp(0.0, 100.0);

        let score_points = self.team_score_rank_key(pid).0;
        let clock = self
            .turn_limit()
            .filter(|limit| *limit > 0 && *limit < 100_000)
            .map_or(1.0, |limit| {
                (self.turn as f64 / limit as f64).clamp(0.0, 1.0)
            });
        let score = if leading_score > 0 {
            (100.0 * clock * score_points.max(0) as f64 / leading_score as f64).clamp(0.0, 100.0)
        } else {
            0.0
        };
        let observed = self.observed_public_empire_stats.get(&pid);

        VictoryRaces {
            science,
            science_projects: completed_projects,
            science_project_target: launches.len(),
            exoplanet_distance,
            exoplanet_distance_target,
            exoplanet_speed,
            techs: observed
                .and_then(|stats| stats.techs)
                .unwrap_or(player.techs.len()),
            tech_total: self.rules.techs.len(),
            culture,
            foreign_tourists,
            culture_target,
            civics: observed
                .and_then(|stats| stats.civics)
                .unwrap_or(player.civics.len()),
            civic_total: self.rules.civics.len(),
            domestic_tourists: self.domestic_tourists(pid),
            rival_domestic,
            leading_domestic,
            religious,
            converted_civs,
            religious_target,
            cities_following_religion: self.cities_following_religion(pid),
            diplomatic,
            diplomatic_points,
            domination,
            controlled_capitals,
            capital_target,
            score,
            score_points,
        }
    }

    /// Which open victory lanes `pid` is furthest along, by the race progress
    /// of [`Self::victory_races`].
    ///
    /// This is what the Mercy Rule's notation names, so it answers with the
    /// lanes rather than the number, and with every lane tied at the front
    /// rather than one of them: a seat holding two races level is a seat the
    /// notation has two things to say about. Lanes are read through
    /// [`Self::victory_lane_open`], so an arena — where four of the six have
    /// nowhere to happen — can only ever be named for the battle it is
    /// actually deciding. Score is left out for the reason it is left out of
    /// the race term in `odds`: it is the standing when the clock runs out,
    /// not a race anybody is running.
    ///
    /// A seat with no progress in any open lane gets an empty answer. That is
    /// a real state — a leader can cross the odds threshold on standing and
    /// tempo alone — and the notation says so by naming no lane.
    pub fn leading_victory_lanes(&self, pid: usize) -> Vec<String> {
        if !self.victory_eligible(pid) {
            return Vec::new();
        }
        let leading_score = self
            .players
            .iter()
            .filter(|p| p.is_major())
            .map(|p| self.team_score_rank_key(p.id).0)
            .max()
            .unwrap_or(0);
        let races = self.victory_races(pid, leading_score);
        let lanes = [
            ("science", races.science),
            ("culture", races.culture),
            ("religious", races.religious),
            ("diplomatic", races.diplomatic),
            ("domination", races.domination),
        ];
        let open = || {
            lanes
                .iter()
                .filter(|(lane, _)| self.victory_lane_open(lane))
        };
        // `total_cmp` rather than `==`: the same ordering the rest of the
        // engine compares race progress with, and the tie this looks for is
        // an exact one — two lanes computed to the same value, not two values
        // that happen to be close.
        let best = open().map(|(_, progress)| *progress).fold(0.0, f64::max);
        if best <= 0.0 {
            return Vec::new();
        }
        open()
            .filter(|(_, progress)| progress.total_cmp(&best) == std::cmp::Ordering::Equal)
            .map(|(lane, _)| (*lane).to_string())
            .collect()
    }

    /// How this game's result is written down and shown: the victory type,
    /// except that a Mercy Rule ending carries the lane notation instead of
    /// the bare word. `None` while no result stands — including a world
    /// playing on past one, which keeps its verdict in
    /// [`Decided::victory_label`].
    pub fn victory_label(&self) -> Option<String> {
        let victory_type = self.victory_type.as_deref()?;
        Some(if victory_type == MERCY_VICTORY {
            mercy_label(&self.mercy_lanes)
        } else {
            victory_type.to_string()
        })
    }

    pub(super) fn victory_eligible(&self, pid: usize) -> bool {
        self.players
            .get(pid)
            .is_some_and(|p| p.alive && p.is_major())
    }

    /// Whether this world can be won this way at all.
    ///
    /// A Civ world answers from the lobby's victory checkboxes. A Tactics
    /// arena answers for itself: there are no cities on it and no way to
    /// found one, so science, culture, religion and diplomacy have nothing to
    /// happen in and could never be reached however the checkboxes were left.
    /// What can happen on an arena is that one side is left standing — the
    /// Domination lane, which on a world with no capitals to capture reduces
    /// to exactly that. Its clock is a deadline rather than a victory lane:
    /// both armies surviving it produces a draw.
    pub(super) fn victory_lane_open(&self, vtype: &str) -> bool {
        if self.is_arena() {
            return vtype == "domination";
        }
        self.victory_conditions.is_enabled(vtype)
    }

    /// The victory lanes this world actually offers, whatever a lobby or a
    /// command line left in `victory_conditions`.
    ///
    /// This is what a client is told, so that the victory tracker shows the
    /// battle a Tactics game is deciding rather than a science race nobody on
    /// the field can run: an arena has no cities, so four of the six lanes
    /// have nowhere to happen and [`Self::victory_lane_open`] refuses them in
    /// any case. Publishing the effective set keeps the display and the rule
    /// the same answer however the world was set up.
    pub fn effective_victory_conditions(&self) -> VictoryConditions {
        if !self.is_arena() {
            return self.victory_conditions;
        }
        VictoryConditions {
            science: false,
            culture: false,
            religious: false,
            diplomatic: false,
            domination: true,
            score: false,
        }
    }

    pub(super) fn set_winner(&mut self, pid: usize, vtype: &str) -> bool {
        if self.play_on_blocks(pid, vtype) {
            return false;
        }
        if !self.is_finished()
            && self.victory_eligible(pid)
            && (self.victory_lane_open(vtype)
                // Mercy answers to its own setup option, not the victory
                // checkboxes: it is a concession rule, not a victory lane.
                || (vtype == MERCY_VICTORY && self.mercy_rule.is_some())
                // The flag answers to the arena objective it was planted by:
                // only a battle set up around one can be won by taking it.
                || (vtype == FLAG_VICTORY && !self.arena_flags.is_empty()))
        {
            // Require-N: short of the requirement, a victory type banks a
            // milestone instead of ending the world. The set dedupes, because
            // culture, religious and diplomatic checks re-fire every turn
            // while their condition holds. Mercy stays terminal: it is a
            // judgement about the whole game, not one lane of it.
            let required = self.effective_required_victories();
            if vtype != MERCY_VICTORY && required > 1 {
                let banked = {
                    let types = self.victories_won.entry(pid).or_default();
                    if !types.insert(vtype.to_string()) {
                        return false;
                    }
                    types.len()
                };
                if banked < required {
                    let name = self.civ_name(pid);
                    let seats: Vec<usize> = self.players.iter().map(|player| player.id).collect();
                    for seat in seats {
                        self.note(
                            seat,
                            "General",
                            format!("{name} banked a {vtype} victory ({banked}/{required} types)"),
                            None,
                        );
                    }
                    return false;
                }
            }
            self.crown(pid, vtype)
        } else {
            false
        }
    }

    pub(super) fn on_unit_lost(&mut self, pid: usize) {
        self.check_elimination(pid);
        self.check_domination();
    }

    /// Who owns each of `units`, asked before something that may kill them.
    pub(super) fn owners_of(&self, units: &[u32]) -> Vec<(u32, usize)> {
        units
            .iter()
            .filter_map(|uid| self.units.get(uid).map(|unit| (*uid, unit.owner)))
            .collect()
    }

    /// [`Self::on_unit_lost`] for the owner of every unit in `stood` that is
    /// gone: units killed by something other than a soldier, which is a blast,
    /// its fallout, a flood or a storm. Those deaths used to ask nobody, so a
    /// civilization whose last Settler died of one stayed in the game for good
    /// with no city and no unit.
    pub(super) fn lost_among(&mut self, stood: Vec<(u32, usize)>) {
        let owners: BTreeSet<usize> = stood
            .into_iter()
            .filter(|(uid, _)| !self.units.contains_key(uid))
            .map(|(_, owner)| owner)
            .collect();
        for owner in owners {
            self.on_unit_lost(owner);
        }
    }

    /// Whether `pid` is already out of a world played to its last
    /// civilization, where a liberated city would bring it back. The Favor for
    /// that buys nothing there, and the AIs took it all the same: two empires
    /// revived three dead rivals ten times in 300 turns, and the war between
    /// them had not ended after 400 (seed 112, 2026-12-24). A city-state is out
    /// for good as well: its city is one of those the last civilization needs.
    pub(super) fn stays_out(&self, pid: usize) -> bool {
        self.plays_to_the_last_civ() && !self.players[pid].alive
    }

    /// Retire everybody a world played to its last civilization has left
    /// without a city, however they lost the last, and crown the survivor if
    /// every city is its own. Asked at every turn boundary, so no way of
    /// losing one can leave the war waiting on nobody. Does nothing in any
    /// other world.
    pub(super) fn retire_the_cityless(&mut self) {
        if !self.plays_to_the_last_civ() {
            return;
        }
        for pid in 0..self.players.len() {
            // The survivor is crowned the moment one side is left.
            if self.is_finished() {
                return;
            }
            self.check_elimination(pid);
        }
        self.check_last_civ_standing();
    }

    /// Whether `pid` is out, asked after a unit of it is gone. A seat that has
    /// not founded yet stays in with its Settler.
    pub(super) fn check_elimination(&mut self, pid: usize) {
        self.retire_if_out(pid, true);
    }

    /// Whether `pid` is out, asked after it lost a city. With the last one it
    /// is, and a Settler elsewhere does not save it: it vanishes in the second
    /// of the defeat (docs/FIDELITY.md, "The last city is the end").
    pub(super) fn check_last_city(&mut self, pid: usize) {
        self.retire_if_out(pid, false);
    }

    fn retire_if_out(&mut self, pid: usize, a_settler_counts: bool) {
        // The camp-based Barbarian seat is permanently alive. The separate
        // Free Cities seat becomes dormant again after its last city joins a
        // civilization and its last unit has fallen.
        if !self.players[pid].alive || self.barb_pid == Some(pid) {
            return;
        }
        // Last army standing. On an arena a side is its army: it has no city
        // to lose and no Settler to found one with, so the ordinary test —
        // no city and no Settler left — would wipe out both sides the moment
        // the first casualty of the battle fell. What ends a side here is
        // running out of units, and nothing else does.
        if self.is_arena() {
            if self.units.values().any(|unit| unit.owner == pid) {
                return;
            }
            // A side that still holds its city is not finished *if the city
            // can put a unit back on the field*: granted Production finishes
            // the next unit off the queue, and granted Gold buys one. Losing
            // the last unit ends a side only when it has nothing left to
            // field one with — which is the moment the last unit falls when
            // the arena seats no cities, and equally when it seats one but
            // grants neither Production nor Gold, the stock arena since the
            // grants went to zero. Without this the stock battle could not
            // be won by annihilation: the side that lost its whole army
            // would stand "alive" behind a city that will never build, and
            // the side that destroyed it, if it had no melee left to walk
            // in, would be handed a draw at the clock for winning the fight.
            if self.cities.values().any(|city| city.owner == pid)
                && (self.tactics.production > 0 || self.tactics.gold > 0)
            {
                return;
            }
            self.players[pid].alive = false;
            self.active_trade_deals
                .retain(|deal| deal.from != pid && deal.to != pid);
            self.pending_deals
                .retain(|deal| deal.from != pid && deal.to != pid);
            self.sync_war_log();
            self.check_last_civ_standing();
            return;
        }
        if self.unseen_city_owners.contains(&pid) {
            return;
        }
        if self.cities.values().any(|c| c.owner == pid) {
            return;
        }
        // What a Free City trained itself outlives it, but holds no world open.
        // The host can also show raiders with camps disabled. Losing one
        // unit cannot clear the surviving raiders off the planning board.
        if (self.players[pid].is_free_city
            || (self.barb_pid.is_none() && self.players[pid].is_barbarian))
            && !self.plays_to_the_last_civ()
            && self.units.values().any(|u| u.owner == pid)
        {
            return;
        }
        // A world played to its last civilization is past founding. One Settler
        // adrift at sea used to hold such a world open for 37 turns with
        // nothing else to its name, in sight of five enemies (seed 5,
        // 2026-12-24).
        if a_settler_counts
            && !self.plays_to_the_last_civ()
            && self
                .units
                .values()
                .any(|u| u.owner == pid && u.kind == "settler")
        {
            return;
        }
        self.players[pid].alive = false;
        self.active_trade_deals
            .retain(|deal| deal.from != pid && deal.to != pid);
        self.pending_deals
            .retain(|deal| deal.from != pid && deal.to != pid);
        // An ally keeps no Alliance with nobody: it would count as its one of
        // that kind until its thirty turns ran out.
        for other in (0..self.players.len()).filter(|other| *other != pid) {
            self.void_agreements(pid, other);
        }
        // A civilization's fall leaves its cities with their takers for good (`af0ba0`).
        let occupied = |city: &&City| city.occupied_from == Some(pid);
        let ceded: Vec<u32> = (self.cities.values().filter(occupied))
            .map(|city| city.id)
            .collect();
        for cid in ceded {
            self.cede_occupied_city(cid);
        }
        if self.players[pid].is_minor {
            for player in self.players.iter_mut() {
                player.envoys.retain(|(minor, _)| *minor != pid);
            }
            self.cancel_quests_of(pid);
        }
        for uid in self.player_unit_ids(pid) {
            self.remove_unit(uid);
        }
        // Every war this civilization was fighting ended the moment it
        // stopped existing; close those records now so they carry the turn it
        // happened rather than the turn something else touched diplomacy.
        self.sync_war_log();
        self.check_last_civ_standing();
    }

    pub(super) fn check_domination(&mut self) {
        let majors: Vec<usize> = self
            .players
            .iter()
            .filter(|p| p.is_major())
            .map(|p| p.id)
            .collect();
        if majors.len() < 2 {
            return;
        }
        for candidate in majors.iter().copied().filter(|p| self.victory_eligible(*p)) {
            if self.holds_every_original_capital(candidate, |capital| capital.owner) {
                self.set_winner(candidate, "domination");
                return;
            }
        }
    }

    /// "To win a Domination victory, you must capture all original
    /// civilization Capitals": whether `candidate` or someone on its team
    /// holds every one of them, its own included. A civilization that has
    /// lost its own Capital cannot win this way until its side has it back,
    /// and an opponent's that changed hands to another opponent does not
    /// count (`REQUIREMENT_TEAM_DOMINATION_VICTORY`, `d68d70`). `holder` says
    /// whose a Capital is, for a caller who asks about a capture to come.
    pub(crate) fn holds_every_original_capital(
        &self,
        candidate: usize,
        holder: impl Fn(&City) -> usize,
    ) -> bool {
        let ours = |player: usize| player == candidate || self.same_team(candidate, player);
        self.players
            .iter()
            .filter(|player| player.is_major())
            .all(|founder| {
                let capital = self
                    .cities
                    .values()
                    .find(|city| city.is_capital && city.original_owner == founder.id);
                match capital {
                    // On an arena a side can fall with its city still
                    // standing in its own name — its last unit gone and no
                    // grant to field another — and a battle is decided by
                    // the armies, so a defeated seat's empty city satisfies
                    // the lane the way a defeated seat with no city does
                    // below. A world never reaches this: a civilization that
                    // owns a city is by definition still in the game.
                    Some(capital) => ours(holder(capital)) || (self.is_arena() && !founder.alive),
                    // The engine begins with settlers, so a Capital can be
                    // missing rather than lost. Defeating a civ before it
                    // founds one satisfies that seat, and a candidate that
                    // has never founded its own has none to have lost.
                    None => founder.id == candidate || !founder.alive,
                }
            })
    }

    /// Whether the game has been asked to carry on past a decided result.
    pub fn played_on(&self) -> bool {
        self.decided.is_some()
    }

    /// Whether this game has reached any terminal result. Most results name a
    /// winner; a Tactics battle that reaches its selected deadline is the one
    /// deliberate exception.
    pub fn is_finished(&self) -> bool {
        self.winner.is_some() || self.is_draw()
    }

    /// Whether the terminal result is a draw rather than a victory.
    pub fn is_draw(&self) -> bool {
        self.winner.is_none() && self.victory_type.as_deref() == Some(DRAW_RESULT)
    }

    /// A played-on world has explicitly left its original turn cap behind.
    /// Keep the configured cap itself intact so a save or successor world can
    /// still recover the game settings that created this one.
    pub fn turn_limit(&self) -> Option<u32> {
        (!self.played_on()).then_some(self.max_turns)
    }

    /// Finish an over-cap world when Score is not one of its enabled victory
    /// lanes. The normal end-turn path always tries the score tiebreak at the
    /// cap, but `set_winner` correctly refuses a disabled lane; an unattended
    /// server would otherwise keep stepping the same world forever.
    ///
    /// Returns `true` when this call made the world terminal. A played-on
    /// world has no cap, and a Score-enabled world is left to the ordinary
    /// tiebreak in [`Self::do_end_turn`].
    pub(crate) fn finish_at_turn_limit(&mut self) -> bool {
        if self.is_finished()
            || self.played_on()
            || self.turn <= self.max_turns
            || self.victory_lane_open("score")
        {
            return false;
        }
        if self.is_arena() {
            return self.declare_draw();
        }

        self.victory_type = Some(DRAW_RESULT.to_string());
        let seats: Vec<usize> = self.players.iter().map(|player| player.id).collect();
        for seat in seats {
            self.note(
                seat,
                "General",
                format!(
                    "The game reached its turn limit ({}) without an enabled victory",
                    self.max_turns
                ),
                None,
            );
        }
        true
    }

    /// The turn this world is reported on.
    ///
    /// The counter advances before the final world updates. A victory can
    /// land there (e.g. Culture) before the score tiebreak or draw. Date any
    /// such result on the last playable turn. An extension has no limit.
    pub fn reported_turn(&self) -> u32 {
        match (self.is_finished(), self.turn_limit()) {
            (true, Some(limit)) => limit.min(self.turn),
            _ => self.turn,
        }
    }

    /// Carry on past the result this game already reached.
    ///
    /// The verdict is kept in `decided` and the world becomes live again with
    /// no turn limit. `UntilNextVictory` suppresses that exact winner and path,
    /// and those of every result played past before it, so an
    /// already-satisfied Culture or Domination condition cannot instantly
    /// re-declare the same result; every genuinely later result can still land. `Indefinite` suppresses every later result.
    /// `LastCivStanding` suppresses them too and sets every civilization left
    /// against every other, so the one result still open is the one that owns
    /// every city.
    ///
    /// Returns `false` when there is no result to play on past, and when one
    /// side already owns every city of a world asked to play to that.
    pub fn play_on(&mut self, mode: PlayOnMode) -> bool {
        let (Some(winner), Some(victory_type)) = (self.winner, self.victory_type.clone()) else {
            return false;
        };
        if mode == PlayOnMode::LastCivStanding && self.last_side_standing().is_some() {
            return false;
        }
        // Read before `decided` is set: a played-on world has no turn limit
        // left to date a final-round result against.
        let decided_on = self.reported_turn();
        // The verdict on the finish screen is the one played past; those before
        // it are kept beside it, because what won them is still true.
        let mut earlier = Vec::new();
        if let Some(before) = self.decided.take() {
            earlier = before.earlier;
            earlier.push((before.winner, before.victory_type));
        }
        self.decided = Some(Decided {
            winner,
            victory_type: victory_type.clone(),
            // Moved rather than copied: the extension is a live, undecided
            // world again, and a later ending of its own must not be labelled
            // with the lanes that ended the game before it.
            mercy_lanes: std::mem::take(&mut self.mercy_lanes),
            turn: decided_on,
            mode,
            earlier,
        });
        self.winner = None;
        self.victory_type = None;
        let seats: Vec<usize> = self.players.iter().map(|player| player.id).collect();
        for seat in seats {
            self.note(
                seat,
                "General",
                // A note is a predicate: the chronicle prints it after the
                // seat's own name, so "Rome plays on until the next victory".
                match mode {
                    PlayOnMode::UntilNextVictory => "plays on until the next victory".to_string(),
                    PlayOnMode::Indefinite => "plays on indefinitely".to_string(),
                    PlayOnMode::LastCivStanding => {
                        "plays on until one civ owns every city".to_string()
                    }
                },
                None,
            );
        }
        if mode == PlayOnMode::LastCivStanding {
            self.open_the_final_war();
            // Whoever had only a Settler left is out already, and that can
            // leave one side: the world ends where it stands.
            self.retire_the_cityless();
            if self.is_finished() {
                return true;
            }
        }
        // A decided game stopped mid-turn: whoever is up has to be given their
        // turn again, or the extension opens on a seat that cannot act.
        self.begin_turn(self.current);
        self.sync_war_log();
        true
    }

    /// Whether a play-on extension refuses this result outright.
    pub(super) fn play_on_blocks(&self, pid: usize, vtype: &str) -> bool {
        self.decided
            .as_ref()
            .is_some_and(|decided| match decided.mode {
                PlayOnMode::Indefinite => true,
                PlayOnMode::LastCivStanding => vtype != LAST_CIV_VICTORY,
                // A team is announced as one winner, whichever member met the
                // condition, so its other members would only repeat it.
                PlayOnMode::UntilNextVictory => self
                    .team_members(pid)
                    .into_iter()
                    .any(|member| decided.already_given(member, vtype)),
            })
    }

    /// Whether this world can now only end with one civilization owning every
    /// city.
    pub fn plays_to_the_last_civ(&self) -> bool {
        self.decided
            .as_ref()
            .is_some_and(|decided| decided.mode == PlayOnMode::LastCivStanding)
    }

    /// The civilization left once every other is gone, or `None` while there
    /// is still one to fight. City-states, barbarians and Free Cities are not
    /// civilizations here. A team counts as one side, because teammates can
    /// never be at war and two of them could otherwise play on forever.
    fn last_side_of_civs(&self) -> Option<usize> {
        let mut living = self
            .players
            .iter()
            .filter(|player| player.alive && player.is_major())
            .map(|player| player.id);
        let first = living.next()?;
        living
            .all(|other| self.same_team(first, other))
            .then_some(first)
    }

    /// The civilization every city on the map belongs to, or `None` while
    /// anybody else holds one: a rival, a city-state or the Free Cities
    /// (operator, 2026-12-26: "go until all cities belong to 1 civ. not just
    /// all capitals"). A team counts as one side. A battlefield is won by
    /// armies, so there the last side of civilizations is enough.
    pub fn last_side_standing(&self) -> Option<usize> {
        let last = self.last_side_of_civs()?;
        let ours = |seat: usize| seat == last || self.same_team(last, seat);
        // The seats are asked as well as the cities: a planning board leaves
        // out the cities its own seat has not seen.
        let owns_every_city = self.is_arena()
            || self.cities.values().all(|city| ours(city.owner))
                && self.players.iter().all(|player| {
                    !player.alive || ours(player.id) || self.barb_pid == Some(player.id)
                });
        owns_every_city.then_some(last)
    }

    /// Whether these two are at war for good in a world played to its last
    /// civilization: both are still in it, on different sides. No treaty, deal
    /// or Congress ends that war. City-states join it when the last side of
    /// civilizations has only their cities left to take.
    pub fn fight_to_the_last(&self, a: usize, b: usize) -> bool {
        if a == b || !self.plays_to_the_last_civ() || self.same_team(a, b) {
            return false;
        }
        let (Some(first), Some(second)) = (self.players.get(a), self.players.get(b)) else {
            return false;
        };
        if !first.alive || !second.alive {
            return false;
        }
        match (first.is_major(), second.is_major()) {
            (true, true) => true,
            (true, false) => second.is_city_state() && self.last_side_of_civs().is_some(),
            (false, true) => first.is_city_state() && self.last_side_of_civs().is_some(),
            (false, false) => false,
        }
    }

    /// Put every civilization left at war with every other, and void the
    /// agreements that could keep any two of them from fighting: an Emergency
    /// under way or before the Congress is one, for its members keep peace
    /// with each other, and an offer still on the table is another.
    pub(super) fn open_the_final_war(&mut self) {
        self.pending_emergencies.clear();
        self.active_emergencies.clear();
        self.aid_requests.clear();
        self.pending_deals.clear();
        self.drop_emergency_ballots();
        for (first, second) in self.final_war_pairs() {
            self.at_war.insert(pair(first, second));
            self.peace_treaties.remove(&pair(first, second));
            self.end_bilateral_relations_for_war(first, second);
            // The Envoys go home, as after any declaration on a city-state.
            // Left there they arm the city against us: it fights with one
            // Strength for each its Suzerain has sent, and one last city-state
            // held out against 73 cities for 300 turns (seed 7128).
            for (civ, minor) in [(first, second), (second, first)] {
                if self.players[minor].is_city_state() {
                    self.set_envoys(civ, minor, 0);
                }
            }
        }
    }

    /// Everybody [`Self::fight_to_the_last`] sets against each other now.
    fn final_war_pairs(&self) -> Vec<(usize, usize)> {
        let seats = 0..self.players.len();
        seats
            .clone()
            .flat_map(|first| {
                seats
                    .clone()
                    .skip(first + 1)
                    .map(move |second| (first, second))
            })
            .filter(|(first, second)| self.fight_to_the_last(*first, *second))
            .collect()
    }

    /// End the Friendship, the Open Borders and the Alliance of two players.
    fn void_agreements(&mut self, first: usize, second: usize) {
        for (seat, other) in [(first, second), (second, first)] {
            let player = &mut self.players[seat];
            player.friends_until.remove(&other);
            player.open_borders_until.remove(&other);
            player.alliances.remove(&other);
        }
    }

    /// Crown whoever owns every city of a world played on to its last
    /// civilization. With no rival civilization left and cities still to
    /// take, the war goes on against everybody who holds one.
    fn check_last_civ_standing(&mut self) {
        if !self.plays_to_the_last_civ() || self.is_finished() {
            return;
        }
        if let Some(survivor) = self.last_side_standing() {
            self.crown(survivor, LAST_CIV_VICTORY);
        } else if self
            .final_war_pairs()
            .into_iter()
            .any(|(first, second)| !self.at_war.contains(&pair(first, second)))
        {
            self.open_the_final_war();
            self.sync_war_log();
            for seat in self
                .last_side_of_civs()
                .map_or(Vec::new(), |last| self.team_members(last))
            {
                self.note(
                    seat,
                    "General",
                    "has no rival left and fights on for the cities it does not own",
                    None,
                );
            }
        }
    }

    /// The Require-N setting, clamped to what the lobby actually enabled:
    /// requiring more victory types than exist could never be satisfied, and
    /// zero — a save written before the option existed — is the stock
    /// single-victory game.
    pub fn effective_required_victories(&self) -> usize {
        // A battle has one victory type: last army standing. Its clock ends
        // in a draw and is not a second lane to require.
        if self.is_arena() {
            return 1;
        }
        let enabled = VictoryConditions::NAMES
            .iter()
            .filter(|name| self.victory_lane_open(name))
            .count();
        self.required_victory_types.clamp(1, enabled.max(1))
    }

    /// End a Tactics battle at its deadline without crediting either side.
    pub(super) fn declare_draw(&mut self) -> bool {
        if self.is_finished() || self.played_on() {
            return false;
        }
        self.victory_type = Some(DRAW_RESULT.to_string());
        let seats: Vec<usize> = self.players.iter().map(|player| player.id).collect();
        for seat in seats {
            self.note(
                seat,
                "General",
                format!(
                    "The Tactics battle ended in a draw after {} turns",
                    self.max_turns
                ),
                None,
            );
        }
        true
    }

    /// Declare the result: the tail of every victory, shared by the normal
    /// single-victory path, the Require-N completion, and the turn-limit
    /// most-banked-types award. Checks only what every caller must respect —
    /// play-on and an already-decided world — so type legality stays with
    /// [`Self::set_winner`].
    pub(super) fn crown(&mut self, pid: usize, vtype: &str) -> bool {
        if self.is_finished() || self.play_on_blocks(pid, vtype) {
            return false;
        }
        self.winner = Some(pid);
        self.victory_type = Some(vtype.to_string());
        let winners = self.team_members(pid);
        let winner = if winners.len() > 1 {
            let names = winners
                .iter()
                .map(|winner| self.civ_name(*winner))
                .collect::<Vec<_>>()
                .join(" and ");
            format!("Team {names}")
        } else {
            self.civ_name(pid)
        };
        // A Mercy Rule ending is announced by its notation rather than called
        // a "mercy victory": the rule is a concession, and what there is to
        // report is the lane the board was being decided on when it fired.
        let verdict = if vtype == MERCY_VICTORY {
            format!("won by {}", mercy_label(&self.mercy_lanes))
        } else if vtype == FLAG_VICTORY {
            // The verdict names the deed: a flag battle is not "a flag
            // victory", it is the flag captured.
            "captured the flag".to_string()
        } else if vtype == LAST_CIV_VICTORY {
            if winners.len() > 1 {
                "own every city: the last civilizations standing".to_string()
            } else {
                "owns every city: the last civilization standing".to_string()
            }
        } else {
            format!("won a {vtype} victory")
        };
        let seats: Vec<usize> = self.players.iter().map(|player| player.id).collect();
        for seat in seats {
            self.note(seat, "General", format!("{winner} {verdict}"), None);
        }
        true
    }
}
