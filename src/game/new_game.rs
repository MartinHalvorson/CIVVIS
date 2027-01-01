//! Setting up a new game: who plays, on which world, and what stands there on
//! turn 1.
//!
//! [`Game::new_with`] is the one real constructor, a list of steps. Their order is
//! part of every seed: each draws from the game's one stream of numbers or from a
//! stream of its own, so a step moved or a draw added deals every seed another
//! world.
//!
//! **A new field of [`Game`]** gets its starting value in
//! [`GameOptions::empty_board`], for a new game and a loaded one alike, and
//! `Game::clone_for_decision_view` says what a player is shown of it. A saved one
//! also goes into `GameSer` and its two conversions in `game/save.rs`. A new field of
//! `HostMirror` that is not saved needs none of this.

use super::*;
use crate::leaders::{self, Leader};

mod ffa;
mod league_minor_sites;
mod premier;

/// A resolved world, the major starts in lobby order and the starting
/// locations of the named city-states.
type RecordedForces = Vec<Vec<(Name, Pos)>>;
type PremierLayout = (
    WorldMap,
    Vec<Pos>,
    Vec<(Pos, String)>,
    Option<RecordedForces>,
);

impl Game {
    /// Match the generated game's construction order. Resolve a recorded
    /// board against this roster's actual rules before granting any sight.
    pub(crate) fn from_premier_layout(
        options: GameOptions,
        layout: impl FnOnce(&Rules) -> Result<PremierLayout, String>,
    ) -> Result<Game, String> {
        let leaders = options.leaders_by_name();
        let (options, rules, majors, _) = options.roster_and_rules();
        if leaders.len() != 8 || leaders.iter().any(|(i, l)| majors[*i] != l.civ) {
            return Err("a drafted leader was replaced".into());
        }
        let (map, starts, minors, armies) = layout(&rules)?;
        let mut rng = Rng::new(options.seed);
        let moon_deposits = Self::roll_moon_deposits(&rules, &mut rng);
        let mut game = options.empty_board(rules, map, rng);
        game.moon_deposits = moon_deposits.into();
        game.forest_at_start = game.forest_tiles();
        game.name_the_leaders(leaders, &majors);
        game.create_majors(&options, &majors);
        if let Some(troops) = armies {
            game.recorded_deployment(&starts, minors, &troops)?;
        } else {
            game.deploy_majors(&options, &starts);
            for (pos, name) in minors {
                if options.premier_first_settlers() {
                    game.deal_premier_minor(pos, name);
                } else {
                    game.deploy_city_state(pos, name);
                }
            }
        }
        Ok(game.finish_opening(&options))
    }

    /// Of a board that has been decided on, keep only who was on it: the players,
    /// cities and units, and what the host said of them. The next board needs those
    /// to tell which of its ids is whose. It is built while this one is still held,
    /// and the map and all that was worked out on it are most of a board.
    pub fn keep_only_who_was_there(&mut self) {
        self.map.tiles = Default::default();
        self.vision = Default::default();
        self.vision_frames = Default::default();
        self.routing = Default::default();
        self.route_scratch = Default::default();
        self.memo = Default::default();
        self.query_memo = Default::default();
        self.attack_reach_cache = Default::default();
        self.remembered_under = Default::default();
        self.visibility_batch = Default::default();
        self.spy_menus = Default::default();
        self.route_menu = None;
        self.log = Default::default();
    }

    /// Both decision workers rebuild the same host board. Generating a game
    /// first leaves the opening units' sight, travel and discoveries behind
    /// even after erasing every tile. Start with player slots and unknown
    /// terrain. Install its rules before any player keeps a copy of them.
    pub(crate) fn empty_mirror(options: GameOptions) -> Game {
        let (options, mut rules, majors, city_states) = options.roster_and_rules();
        Rules::edit(&mut rules).enable_unknown_terrain();
        let mut map = WorldMap::new(options.width, options.height);
        let unknown = Name::new("unknown");
        for tile in map.tiles.values_mut() {
            tile.terrain = unknown;
        }
        let mut game = options.empty_board(rules, map, Rng::new(options.seed));
        for civ in majors.iter().take(options.players) {
            game.players
                .push(Player::new(game.players.len(), civ, false));
        }
        for index in city_states.into_iter().take(options.city_states) {
            let name = &game.rules.city_states.roster[index].name;
            game.players
                .push(Player::new(game.players.len(), name, true));
        }
        game.ensure_free_city_player();
        game.loose_the_barbarians();
        game.open_in_start_era();
        game.maori_know_the_sea();
        game.open_age_thresholds();
        game.pay_start_era();
        game.refresh_great_person_offers();
        game
    }

    /// The one real constructor. Everything the setup screen can choose lives
    /// in [`GameOptions`]; the older positional constructors delegate here.
    pub fn new_with(options: GameOptions) -> Game {
        Self::generate_board(options, None)
    }

    fn generate_board(options: GameOptions, trade_profile: Option<DuelTrades>) -> Game {
        let leaders = options.leaders_by_name();
        let (options, rules, majors, city_states) = options.roster_and_rules();
        let mut rng = Rng::new(options.seed);
        let resources = if trade_profile == Some(DuelTrades::CplFfa) {
            mapgen::ResourceProfile::CplFfa
        } else {
            options.resources
        };
        let (map, mut starts) =
            options.generate_the_world(&rules, &majors, &city_states, resources, &mut rng);
        // After the world, deliberately: a ruleset with nothing on the Moon
        // draws no numbers here, so a classic game rolls exactly the map it
        // always did from a given seed.
        let moon_deposits = Self::roll_moon_deposits(&rules, &mut rng);

        let mut g = options.empty_board(rules, map, rng);
        g.duel_trades = trade_profile;
        g.moon_deposits = moon_deposits.into();
        g.forest_at_start = g.forest_tiles();
        let stationed = options.players.min(starts.len());
        let (major_starts, minor_starts) = starts.split_at_mut(stationed);
        g.name_the_leaders(leaders, &majors);
        g.seat_the_majors(&options, &majors, major_starts, minor_starts);
        g.seat_the_city_states(&options, &city_states, major_starts, minor_starts);
        g.finish_opening(&options)
    }

    // Keep turn-one systems and visibility identical on generated and imported worlds.
    fn finish_opening(self, options: &GameOptions) -> Game {
        let mut g = self;
        // Rise & Fall always reserves a non-playable Free Cities seat. It is
        // dormant until the first Loyalty revolt, so it neither receives a
        // start nor consumes a turn in games where every city stays loyal.
        g.ensure_free_city_player();
        // No third force on a battlefield: barbarian camps on an arena a
        // dozen tiles across would decide more battles than the two sides do.
        if options.barbarians && !options.map_script.is_battlefield() {
            g.loose_the_barbarians();
        }
        g.open_in_start_era();
        g.maori_know_the_sea();
        g.open_age_thresholds();
        g.pay_start_era();
        for civic in ["natural_history", "cultural_heritage"] {
            let known = Name::new(civic);
            if g.players
                .iter()
                .any(|p| p.is_major() && p.civics.contains(&known))
            {
                g.lay_antiquities_for(civic);
            }
        }
        // Each side of an arena is studying something from its first turn:
        // the arena chooses its own research, identically for both — after
        // the start era has dealt the techs the choice is made from.
        if g.is_arena() {
            for seat in 0..options.players {
                g.arena_auto_research(seat);
            }
        }
        g.refresh_great_person_offers();
        g.refresh_all_visibility();
        g
    }
}

impl GameOptions {
    fn roster_and_rules(self) -> (Self, Arc<Rules>, Vec<String>, Vec<usize>) {
        let options = self;
        let mut rules =
            Rules::for_game(options.seed, None, options.base_ruleset, options.future_era);
        let options = options.settled(&rules);
        let majors = options.draw_the_majors(&rules);
        if !options.expanded_roster()
            && majors
                .iter()
                .any(|civ| !leader_roster::uses_civ6_mechanics(civ))
        {
            leader_roster::install_neutral_identities(Rules::edit(&mut rules), &majors);
        }
        let city_states = options.draw_the_city_states(&rules);
        (options, rules, majors, city_states)
    }

    /// The leader of each seat that [`GameOptions::civs`] gives one by name.
    fn leaders_by_name(&self) -> Vec<(usize, &'static Leader)> {
        let expanded = self.expanded_roster();
        let named = self.civs.iter().take(self.players).enumerate();
        named
            .filter_map(|(seat, civ)| Some((seat, Self::selected_leader(civ, expanded)?)))
            .collect()
    }

    /// These options with every value brought into the range the rules have.
    fn settled(mut self, rules: &Rules) -> Self {
        // From here on a seat has a civilization. `leaders_by_name` kept who
        // leads it.
        let expanded = self.expanded_roster();
        for civ in &mut self.civs {
            if let Some(leader) = Self::selected_leader(civ, expanded) {
                *civ = leader.civ.to_string();
            }
        }
        let script = self.map_script;
        // Only an arena is handed an economy, and only a sane one. A scenario
        // is handed the one its battle was fought under, whatever was asked
        // for — see `TacticsRules::for_script`.
        self.tactics = self.tactics.for_script(script);
        // A rung past the end of the ladder is clamped rather than fatal: a
        // client from a later build must not be able to construct a world that
        // reads as a later era than the rules have a tree for.
        self.start_era = self.start_era.min(crate::setup::last_start_era());
        // A custom arena's era is the arena's own setting: one rung, a fresh
        // roll per battle, or a pool's latest — see `TacticsEra`. A named
        // scenario keeps the era its battle was fought in, and every other
        // world keeps the start era it was asked for.
        if script.is_battlefield() && !script.is_scenario() {
            self.start_era = self.tactics.era.start_era(self.start_era, self.seed);
        }
        assert!(
            self.teams.is_empty() || self.teams.len() == self.players,
            "team assignments must be empty or contain one entry per major player"
        );
        self.leader_pool = self.leader_pool.available_or_default();
        self.victory_conditions.diplomatic &= rules.congress_meets();
        assert!(
            rules.difficulties.contains_key(&self.difficulty),
            "unknown difficulty {}",
            self.difficulty
        );
        assert!(
            rules.difficulties.contains_key(&self.barbarian_difficulty),
            "unknown barbarian difficulty {}",
            self.barbarian_difficulty
        );
        assert!(
            rules.speeds.contains_key(&self.speed),
            "unknown game speed {}",
            self.speed
        );
        // A level past the top of the scale plays the top, and a seat that is
        // no major of this game is dropped, rather than either being fatal:
        // the map arrives from command lines and lobby requests alike.
        let (seats, top) = (self.players, rules.top_cheat_level());
        self.seat_cheat_levels.retain(|seat, _| *seat < seats);
        for level in self.seat_cheat_levels.values_mut() {
            *level = (*level).min(top);
        }
        self
    }

    /// The civilizations of the majors, in seat order.
    fn draw_the_majors(&self, rules: &Rules) -> Vec<String> {
        let mut known_civs = rules.civs.keys().cloned().collect::<BTreeSet<_>>();
        known_civs.extend(
            leader_roster::all()
                .iter()
                .filter(|record| record.available)
                // One of Civilization VI's own is known by its rules alone: the
                // older rule sets do not have them all.
                .filter(|record| !leader_roster::uses_civ6_mechanics(&record.civ))
                .map(|record| Name::new(&record.civ)),
        );
        // A scenario names both sides. Its seats are the two fleets rather
        // than two civilizations picked from a pool, and seat 0 is the side
        // that historically moved first, so neither the lobby's roster nor a
        // randomizer gets a say — a Trafalgar fought by Nubia and Scythia
        // would be a map with a misleading name on it.
        if let Some(sides) = self
            .map_script
            .scenario_civs()
            .filter(|_| self.players == 2)
        {
            return sides.iter().map(|civ| (*civ).to_string()).collect();
        }
        let mut majors = if self.randomize_civs {
            let mut rng = Rng::new(self.seed ^ 0x4349_5656_4953_4349);
            if self.first_team_west().is_some() && self.leader_pool == LeaderPool::Civ6 {
                return self.east_west_roster(rules, &known_civs, &mut rng);
            }
            seat_civs_randomized(
                self.players,
                &self.civs,
                &known_civs,
                self.leader_pool,
                &mut rng,
            )
        } else {
            seat_civs(self.players, &self.civs, &known_civs, self.leader_pool)
        };
        // Keep the stock filler and its random stream. A named Expanded
        // civilization can occupy its own slot only in the Premier profile.
        if self.expanded_roster() {
            for (major, choice) in majors.iter_mut().zip(&self.civs) {
                if civvis_rules::premier::expanded::has_identity(rules, choice) {
                    major.clone_from(choice);
                }
            }
        }
        majors
    }

    /// The city-states this world seats, by their places in the ruleset's roster.
    fn draw_the_city_states(&self, rules: &Rules) -> Vec<usize> {
        // Decided before the map so their own sites can steer where they land
        // on a true-start Earth. Its own stream, like the civilization draw
        // above: a world's city-states changing must not shift a single number
        // the generator rolls, or every existing seed would generate a
        // different map.
        let mut rng = Rng::new(self.seed ^ 0x4d49_4e4f_5253_4954);
        crate::city_states::seat_selection(&rules.city_states.roster, self.city_states, &mut rng)
    }

    /// The map, and where each major and then each city-state starts on it.
    fn generate_the_world(
        &self,
        rules: &Rules,
        majors: &[String],
        city_states: &[usize],
        resources: mapgen::ResourceProfile,
        rng: &mut Rng,
    ) -> (WorldMap, Vec<Pos>) {
        // Premier maps draw sites from the board, including for leaders
        // without a True Start Earth position.
        let leader_starts: Vec<_> = majors
            .iter()
            .filter(|_| self.map_script.is_true_start())
            .map(|civ| {
                leader_roster::true_start(civ)
                    .unwrap_or_else(|| panic!("selected leader {civ:?} has no true-start point"))
            })
            .collect();
        let minor_starts: Vec<_> = city_states
            .iter()
            .map(|index| rules.city_states.roster[*index].site())
            .collect();
        let map_size = MapSize::from_dimensions(self.width, self.height)
            .unwrap_or_else(|| MapSize::for_players(self.players));
        let (width, height) = self.map_script.grid_dimensions(self.width, self.height);
        let (map, starts) = mapgen::generate_with_script_and_leader_starts(
            rules,
            width,
            height,
            self.players,
            self.city_states,
            map_size.natural_wonders,
            map_size.continents,
            self.map_script,
            self.map_topology,
            self.map_poles,
            &leader_starts,
            &minor_starts,
            mapgen::MapOptions {
                resources,
                start_position: self.start_position,
                start_era: self.start_era,
                world_age: self.world_age,
                ground: self.map_ground,
                excluded_natural_wonders: self.excluded_natural_wonders,
                first_team_west: self.first_team_west(),
                starts_at_sea: majors
                    .iter()
                    .filter(|civ| mapgen::starts_at_sea(rules, civ))
                    .count(),
            },
            rng,
        );
        // A battle may be asked for with more sides than it has stations; those
        // sides get a seat and nothing on the map.
        assert!(
            starts.len() >= self.players || self.map_script.is_scenario(),
            "a {} by {} {} world has starts for {} of {} majors",
            self.width,
            self.height,
            self.map_script.id(),
            starts.len(),
            self.players
        );
        (map, starts)
    }

    /// A game by these options on `map` before anyone is on it.
    pub(super) fn empty_board(&self, rules: Arc<Rules>, map: WorldMap, rng: Rng) -> Game {
        Game {
            rules,
            vision: std::cell::RefCell::new(VisionCache::default()),
            vision_frames: VisionFrameCache::default(),
            routing: std::cell::RefCell::new(RoutingCache::default()),
            route_scratch: std::cell::RefCell::new(RouteScratch::default()),
            memo: QueryTables::default(),
            query_memo: QueryCache::default(),
            view_rules: Default::default(),
            attack_reach_cache: Arc::new(std::sync::Mutex::new(AttackReachCache::default())),
            remembered_under: SharedVec::default(),
            track_fog_memory: true,
            track_war_ledger: true,
            planning_role: PlanningRole::Off,
            close_unread: false,
            observed_by: None,
            concert_halls: BTreeMap::new(),
            spy_menus: BTreeMap::new(),
            client_luxuries: None,
            deal_quotes: None,
            treaty_terms: None,
            route_menu: None,
            visibility_batch: VisibilityBatch::default(),
            visibility_suppressed: false,
            memory_follows: false,
            trial_seat: None,
            rng,
            seed: self.seed,
            difficulty: self.difficulty.clone(),
            barbarian_difficulty: self.barbarian_difficulty.clone(),
            fixed_barbarian_level: self.fixed_barbarian_level,
            speed: self.speed.clone(),
            human_seats: self.human_seats.clone(),
            handicap_exempt: self.handicap_exempt.clone(),
            seat_cheat_levels: self.seat_cheat_levels.clone(),
            ai_yield_rung: self.ai_yield_rung.clone(),
            ai_space_project_cost_pct: self.ai_space_project_cost_pct,
            ai_late_science_pct: self.ai_late_science_pct,
            ai_yield_curve: self.ai_yield_curve,
            ai_space_tech_floor: self.ai_space_tech_floor,
            ai_luxury_sale_pct: self.ai_luxury_sale_pct,
            ai_leaves_the_statue: self.ai_leaves_the_statue,
            ai_statue_opens: self.ai_statue_opens,
            ai_contests_diplomacy: self.ai_contests_diplomacy,
            ai_theological_attack_pct: self.ai_theological_attack_pct,
            base_ruleset: self.base_ruleset,
            start_era: self.start_era,
            future_era: self.future_era,
            turn_structure: self.turn_structure,
            moon_deposits: CowMap::new(),
            map_script: self.map_script,
            leader_pool: self.leader_pool,
            map_poles: self.map_poles,
            start_position: self.start_position,
            world_age: self.world_age,
            game_speed: GameSpeed::from_id(&self.speed).unwrap_or(GameSpeed::Standard),
            mods: crate::mods::active_names(),
            max_turns: self.max_turns,
            turn: 1,
            current: 0,
            winner: None,
            victory_type: None,
            decided: None,
            victory_conditions: self.victory_conditions,
            no_duel_pacts: false,
            duel_trades: None,
            mercy_rule: self.mercy_rule,
            mercy_evaluator: self.mercy_evaluator,
            mercy_lanes: Vec::new(),
            required_victory_types: self.required_victory_types,
            tactics: self.tactics,
            arena_flags: CowMap::new(),
            victories_won: CowMap::new(),
            next_id: 1,
            map,
            players: Players::default(),
            units: Units::default(),
            spies: CowMap::new(),
            cities: Cities::default(),
            at_war: WarPairs::default(),
            peace_treaties: CowMap::new(),
            wars: CowMap::new(),
            chronicle: Chronicle::default(),
            barb_pid: None,
            barb_camps: CowMap::new(),
            barb_techs: CowSet::new(),
            barb_civics: CowSet::new(),
            barb_naval_camps: CowSet::new(),
            barb_foot_camps: CowSet::new(),
            barb_camp_guards: CowMap::new(),
            barb_scout_homes: CowMap::new(),
            barb_raider_homes: CowMap::new(),
            barb_scout_targets: CowMap::new(),
            barb_camp_targets: CowMap::new(),
            barb_alerted_until: CowMap::new(),
            barb_raid_stages: CowMap::new(),
            barb_plans: CowMap::new(),
            barb_report_pause: CowMap::new(),
            barb_boldness: CowMap::new(),
            barb_next_recruit: CowMap::new(),
            barb_camp_sites: CowMap::new(),
            antiquities: CowMap::new(),
            past_events: CowMap::new(),
            antiquities_laid: false,
            wrecks_laid: false,
            routes: Vec::new(),
            route_ways: Vec::new(),
            world_era: self.start_era,
            world_era_since: 0,
            world_era_countdown_end: None,
            climate_phase: 0,
            forest_at_start: 0,
            deforestation_points: 0,
            deforestation_turns: 0,
            disaster_intensity: self.disaster_intensity,
            disaster_frequency: DEFAULT_DISASTER_FREQUENCY,
            game_modes: self.game_modes.clone().into(),
            disaster_sites: DisasterSites::default(),
            storms: Vec::new(),
            droughts: Vec::new(),
            fires: Vec::new(),
            black_swans: Vec::new(),
            lost_wonders: CowSet::new(),
            retired_great_people: CowSet::new(),
            great_person_offer_costs: CowMap::new(),
            pending_deals: Vec::new(),
            active_trade_deals: SharedVec::default(),
            next_deal_id: 1,
            congress: None,
            next_regular_congress: None,
            active_congress_effects: Vec::new(),
            competition: None,
            aid_requests: Vec::new(),
            competition_lockout_until: CowMap::new(),
            native_competitions: true,
            last_special_session: 0,
            pending_emergencies: Vec::new(),
            active_emergencies: Vec::new(),
            occ: pos_map::UnitIndex::default(),
            city_by_pos: pos_map::CityIndex::default(),
            log: crate::actionlog::ActionLog::new(),
            host: Arc::default(),
        }
    }
}

impl Game {
    /// The leaders a new game was asked for. The one who plays the civilization
    /// anyway is left out, so naming Trajan changes nothing about Rome.
    fn name_the_leaders(&mut self, leaders: Vec<(usize, &'static Leader)>, majors: &[String]) {
        for (seat, leader) in leaders {
            let seated = majors.get(seat).is_some_and(|civ| civ == leader.civ);
            if seated && leaders::who_plays(leader.civ) != Some(leader) {
                Arc::make_mut(&mut self.observed_leader_types)
                    .insert(seat, leader.host.to_string());
                self.leaders_were_picked = true;
            }
        }
    }

    /// Gives every major its seat and its start: a Settler and soldiers, or on an
    /// arena its side of the battle.
    fn seat_the_majors(
        &mut self,
        options: &GameOptions,
        majors: &[String],
        starts: &mut [Pos],
        minors: &[Pos],
    ) {
        let script = options.map_script;
        // Civilization VI decides *which* start a civilization is given from
        // its shipped StartBias rows. Reorder the major sites to honour them
        // before any seat is handed one; True Start Earth is already ordered
        // by the selected roster’s exact coordinates and must not be moved by
        // a generic bias afterward. Neither is a scenario, for the same
        // reason twice over: its seats are the two commanders' own, and a
        // fleet has no terrain preference to bias toward anyway.
        if script != MapScript::TrueStartEarth && !script.is_scenario() {
            // On a copy of the stream, so the game that follows draws what it
            // would have drawn whoever asked for a start.
            let mut rng = self.rng.clone();
            if options.first_team_west().is_some() {
                premier::assign_lines(&self.rules, &self.map, starts, majors, &mut rng);
            } else {
                mapgen::assign_starts_by_bias(&self.rules, &self.map, starts, majors, &mut rng);
                premier::sites::balance(self, options, majors, starts, minors);
            }
        }
        self.create_majors(options, majors);
        // The imported Premier layout already has its verified river edges.
        // Balance only a generated map, before any unit can see it.
        if self.duel_trades == Some(DuelTrades::CplFfa) {
            ffa::check_land_sites(self, starts);
        }
        premier::coast::balance(self, options, starts);
        let league = options.map_ground == mapgen::MapGround::League;
        if league {
            let bias = |civ: &String| self.rules.civs.get(civ)?.start_bias.as_ref();
            let desert = starts
                .iter()
                .zip(majors)
                .filter(|(_, civ)| {
                    bias(civ).is_some_and(|b| b.terrain.iter().any(|t| t.terrain == "desert"))
                })
                .map(|(&at, _)| at)
                .collect();
            mapgen::settle_league_ground(&mut self.map, &self.rules, starts, &desert, self.seed);
        }
        if (league
            || options.premier_minor_spacing()
            || self.duel_trades == Some(DuelTrades::CplFfa))
            && options.start_position == StartPosition::Balanced
        {
            mapgen::balance_premier_resources(&mut self.map, &self.rules, starts, self.seed);
        }
        self.deploy_majors(options, starts);
    }

    fn create_majors(&mut self, options: &GameOptions, majors: &[String]) {
        for (seat, civ) in majors.iter().take(options.players).enumerate() {
            let mut player = Player::new(seat, civ, false);
            player.team = options.teams.get(seat).copied().flatten();
            self.players.push(player);
        }
    }

    fn deploy_majors(&mut self, options: &GameOptions, starts: &[Pos]) {
        let script = options.map_script;
        for (seat, &pos) in starts.iter().enumerate() {
            if script.is_battlefield() {
                self.deploy_an_arena_side(options, seat, pos);
            } else {
                // Above Prince the AI seats open with extra soldiers, and their
                // first cities bring extra Settlers and Builders, as the shipped
                // `Eras.xml` bonus start table describes. An exempt seat opens
                // like a human one. A seat dealt its own cheat level gets that
                // level's units instead.
                self.deal_start_units(seat, pos);
            }
            self.reveal(seat, pos, 3);
        }
        if script.is_battlefield() {
            // The two sides of an arena know perfectly well who they are
            // facing: they were set down at opposite ends of the same field
            // to fight each other. Making the introduction explicit keeps the
            // battle from waiting on somebody's line of sight to reach the
            // far wall before either army will act on the other.
            for first in 0..options.players {
                for second in (first + 1)..options.players {
                    self.record_contact(first, second);
                }
            }
        }
    }

    /// Sets one side of a battle down at its end of the field.
    fn deploy_an_arena_side(&mut self, options: &GameOptions, seat: usize, pos: Pos) {
        let script = options.map_script;
        // A Tactics seat is dropped in as an army, plus at most the
        // one city its economy is granted through. Never a Settler:
        // the arena's single city is placed here at setup or the side
        // has none for the whole battle, so there is no decision
        // about where or whether to found and no early game spent
        // walking to a better spot. No handicap units either, because
        // the whole claim of the arena is that the two sides are even
        // and a difficulty bonus would decide the battle at setup.
        // Both seats receive the identical roster, laid out over
        // their own end of the field.
        if options.tactics.cities > 0 {
            self.found_city_for(seat, pos, None);
        }
        // A flag stands exactly where this side's city would have:
        // the two are alternative answers to the same question, what
        // this side holds and the other side is coming for. Planted
        // before the army is laid out so the deployment can gather
        // around it.
        //
        // At sea it stands off the shore instead. A seat on the naval
        // globe is an island, and no fleet can sail onto one, so a
        // flag planted on the seat itself would be a flag the enemy
        // could never take — a capture-the-flag battle that can only
        // end on the clock. The anchorage is the honest equivalent:
        // the nearest open water to the seat, which is exactly the
        // tile an attacking fleet has to fight its way onto and the
        // defending one has to hold.
        if options.tactics.flag {
            let site = if script.is_naval_battlefield() {
                self.nearest_open_water(pos)
            } else {
                Some(pos)
            };
            if let Some(site) = site {
                self.arena_flags.insert(seat, site);
            }
        }
        // A scenario deals each side its own historical order of
        // battle instead, on the ground that side actually held.
        if script.is_scenario() {
            if script == MapScript::Trafalgar {
                self.deploy_trafalgar_fleet(seat);
            } else {
                self.deploy_historical_scenario(seat, pos);
            }
        } else {
            self.deploy_battlefield_army(seat, pos, script);
        }
    }

    /// Founds the city-states on their `starts`, clear of the majors'.
    fn seat_the_city_states(
        &mut self,
        options: &GameOptions,
        city_states: &[usize],
        major_starts: &[Pos],
        starts: &mut [Pos],
    ) {
        // Seating order is the draw made above, not `CITY_STATE_NAMES`' and no
        // longer the roster's own order either. `city_states::seat_selection`
        // deals the six Suzerain types round-robin and, within a type, takes
        // the identity whose real site is farthest from the ones already
        // taken — so a world's city-states come from six types and six
        // continents rather than from the top of a list that runs through
        // Magna Graecia and the Levant in blocks. It still empties the shipped
        // forty-eight before reaching any other identity, so an ordinary game
        // seats only city-states the real game could have seated.
        //
        // `seats[i]` matches `minor_starts[i]`, which is what let the map
        // generator put each of them on its own ground.
        let seating: Vec<String> = city_states
            .iter()
            .map(|index| self.rules.city_states.roster[*index].name.clone())
            .collect();
        // Only as many city-states as the ruleset has distinct identities for:
        // every modeled city-state carries its own Suzerain bonus, and two
        // seats sharing a name would share that bonus.
        let wanted = options.city_states.min(seating.len());
        let script = options.map_script;
        if script != MapScript::TrueStartEarth && !script.is_scenario() {
            let mut rng = self.rng.clone();
            mapgen::assign_city_states_by_bias(&self.rules, &self.map, starts, &seating, &mut rng);
        }
        let ffa = self.duel_trades == Some(DuelTrades::CplFfa);
        let spacing = options.premier_minor_spacing() || ffa;
        let settlers = options.premier_first_settlers() || ffa;
        // A Settler reserves the same site as its future city, but owns no tiles.
        let mut reserved = major_starts.to_vec();
        for (index, &pos) in starts.iter().enumerate() {
            if self.players.len() - options.players >= wanted {
                break;
            }
            // A spawn the generator had to pack in beside a neighbour is
            // relocated rather than abandoned; dropping it silently produced
            // games with a third of the city-states that were asked for.
            let Some(pos) = self.city_state_site(pos, &reserved) else {
                continue;
            };
            let pos = if spacing {
                let pending = [&reserved[major_starts.len()..], &starts[index + 1..]].concat();
                self.premier_minor_site(pos, major_starts, &pending)
            } else {
                pos
            };
            let name = seating[self.players.len() - options.players].clone();
            if settlers {
                self.deal_premier_minor(pos, name);
                reserved.push(pos);
            } else {
                self.deploy_city_state(pos, name);
            }
        }
    }

    fn deploy_city_state(&mut self, pos: Pos, name: String) {
        let pid = self.players.len();
        self.players.push(Player::new(pid, &name, true));
        let city = self.found_city_for(pid, pos, Some(name));
        // Gathering Storm's Ancient-era minor start is two Warriors, with
        // one more per difficulty step from Emperor onward. City-states do
        // not receive the major AI's Builders or Settlers from the general
        // handicap table.
        self.deal_city_state_start_units(pid, pos);
        // The shipped `StartingBuildings` table grants completed Ancient
        // Walls to every city-state from Immortal upward. Which rungs and
        // which building is `difficulties.json`'s to say now, rather than
        // a rung number and a wall pool written into the setup code.
        self.grant_starting_buildings(city);
    }

    /// Seats the Barbarians. They found their first camps on their own first
    /// turn, when everybody else has moved (`Game::found_barbarian_camps`).
    fn loose_the_barbarians(&mut self) {
        let pid = self.players.len();
        let mut barbarians = Player::new(pid, "Barbarians", true);
        barbarians.is_barbarian = true;
        self.players.push(barbarians);
        self.barb_pid = Some(pid);
    }

    /// Give a city the completed buildings the shipped `StartingBuildings`
    /// table grants a city of its owner's kind at this difficulty.
    ///
    /// *Completed* is the whole of it. These are not a production head start
    /// and not a discount: they are standing when the game opens, with no
    /// technology behind them and nothing left to build. So the building goes
    /// into `buildings`, which is the list every yield, adjacency, tourism
    /// and defence rule in the engine reads, rather than into a counter of
    /// its own — a city-state at Deity is one the challenger has to breach,
    /// not one carrying a note that says it has walls.
    ///
    /// Anything with an outer defence tops the wall pool up exactly the way
    /// finishing it in a city does, through `city_max_wall_hp`, so a second
    /// tier or a mod's own walls need no arithmetic here.
    ///
    /// ⚠ `MinorOnly` is a partition, not a permission: a row is granted to
    /// city-states or to majors, never to both, which is why one flag decides
    /// each side. Every major-side row of the shipped table is keyed on the
    /// start era and carries no `MinDifficulty` at all, so with the shipped
    /// ladder this reaches only city-states.
    fn grant_starting_buildings(&mut self, cid: u32) {
        let minor = self.players[self.cities[&cid].owner].is_minor;
        let granted: Vec<Name> = self
            .difficulty_spec()
            .starting_buildings
            .iter()
            .filter(|row| row.minor_only == minor)
            .map(|row| Name::new(&row.building))
            .collect();
        for building in granted {
            self.put_up_complete(cid, building);
        }
    }

    /// `building` stands in `cid`, unless it does already.
    pub(super) fn put_up_complete(&mut self, cid: u32, building: Name) {
        if self.cities[&cid].buildings.contains(&building) {
            return;
        }
        let outer_defense = self.rules.buildings[&building].outer_defense;
        // Setup hands out the difficulty's before `open_in_start_era` moves the
        // world era, so those are stamped with the Ancient era the shipped row
        // itself names.
        let era = self.world_era;
        let city = self.cities.get_mut(&cid).unwrap();
        city.buildings.push(building);
        city.building_eras.insert(building, era);
        if outer_defense > 0 {
            let pool = self.city_max_wall_hp(&self.cities[&cid]);
            let city = self.cities.get_mut(&cid).unwrap();
            city.wall_hp = (city.wall_hp + outer_defense).min(pool);
        }
    }

    /// Where a city-state assigned to `preferred` should actually settle.
    /// That tile is used when it clears every major start and existing city by
    /// the stock four-tile minimum; otherwise the roomiest legal tile on the
    /// map stands in, and `None` means the map has no room left at all.
    fn city_state_site(&self, preferred: Pos, major_spawns: &[Pos]) -> Option<Pos> {
        let clear = |pos: Pos| {
            major_spawns
                .iter()
                .all(|start| self.wdist(pos, *start) >= 4)
                && self.cities.values().all(|c| self.wdist(pos, c.pos) >= 4)
        };
        if clear(preferred) {
            return Some(preferred);
        }
        self.map
            .tiles
            .values()
            .filter(|tile| {
                !self.rules.is_water(tile)
                    && self.rules.is_passable(tile)
                    && tile.improvement.is_none()
                    && tile.owner_city.is_none()
                    && clear(tile.pos)
            })
            .max_by_key(|tile| {
                let room = major_spawns
                    .iter()
                    .map(|start| self.wdist(tile.pos, *start))
                    .chain(self.cities.values().map(|c| self.wdist(tile.pos, c.pos)))
                    .min()
                    .unwrap_or(i32::MAX);
                (room, tile.pos)
            })
            .map(|tile| tile.pos)
    }

    /// Setup can grant more same-class units than fit on a coastal city's
    /// center and first ring. Ordinary production rightly fails when that local
    /// placement area is full; starting forces instead spill into the nearest
    /// legal empty tile inside the city-state's local defense area.
    /// The army one side of a Tactics battlefield is dropped in with, on an
    /// arena of `tiles` hexes of ground.
    ///
    /// A company is the Ancient counter cycle entire, so that no unit on the
    /// field is without something that beats it and something it beats:
    /// melee, anti-cavalry that punishes a charge, ranged that punishes
    /// standing still, and the light and heavy horse that punish an
    /// unsupported flank. Both sides receive the same list, so what separates
    /// them is where they put it.
    ///
    /// Bigger fields take more companies, at a constant density of roughly
    /// one unit per twelve hexes of ground — the same battle on more room
    /// rather than the same army wandering a larger map looking for it.
    pub fn battlefield_army(tiles: usize, script: MapScript) -> Vec<&'static str> {
        const COMPANY: [&str; 8] = [
            "warrior",
            "warrior",
            "spearman",
            "spearman",
            "archer",
            "archer",
            "horseman",
            "heavy_chariot",
        ];
        // A squadron is the Ancient naval cycle entire, which is a shorter
        // cycle than the land one: the ruleset gives the age exactly two
        // warships, and they answer each other. The galley closes and boards,
        // which is what punishes a quadrireme for keeping its distance; the
        // quadrireme shoots, which is what punishes a galley for crossing the
        // open water between them. There is no third arm at sea in this era —
        // no anti-cavalry to hold a line and no horse to turn a flank — so
        // the squadron is an even split rather than the land company's spread
        // across five roles.
        const SQUADRON: [&str; 8] = [
            "galley",
            "quadrireme",
            "galley",
            "quadrireme",
            "galley",
            "quadrireme",
            "galley",
            "quadrireme",
        ];
        // Bigger fields take more companies, but only up to two. Density is
        // not the point past that: a Tactics battle is decided by what a
        // manageable force does with the room it has, and a diameter-20 globe
        // filled to a constant one-unit-per-twelve-hexes would be a different
        // mode — hundreds of units a side, and a turn spent issuing orders
        // rather than a battle. The larger globes are deliberately the same
        // battle given more room to be fought over.
        let companies = tiles.div_ceil(100).clamp(1, 2);
        let order = if script.is_naval_battlefield() {
            &SQUADRON
        } else {
            &COMPANY
        };
        order
            .iter()
            .cycle()
            .take(order.len() * companies)
            .copied()
            .collect()
    }

    /// The closest water a ship could be on to `anchor`, or `None` if there is
    /// none within reach of it.
    ///
    /// Ties break on position so the same world always answers the same tile:
    /// a naval arena plants its flag with this, and a flag that moved between
    /// two runs of the same seed would make the battle unreproducible.
    fn nearest_open_water(&self, anchor: Pos) -> Option<Pos> {
        // Four rings out. A seat on the naval globe is an islet a handful of
        // tiles across with open sea around it, so the answer is normally one
        // or two steps away; the radius is a bound on the search rather than a
        // distance the water is expected to be at.
        let mut candidates = self.wdisk(anchor, 4);
        candidates.sort_by_key_shared(|pos| (self.wdist(anchor, *pos), *pos));
        candidates.into_iter().find(|pos| {
            self.map
                .get(*pos)
                .is_some_and(|tile| self.rules.is_passable(tile) && self.rules.is_water(tile))
        })
    }

    /// Set out one side's opening army on a Tactics battlefield.
    ///
    /// The army is laid out over the side's own end of the field, working
    /// outward from its start, rather than stacked on the start itself: a
    /// column of units on one hex is not a formation, it is a queue, and the
    /// first turns of the battle would be spent unstacking it. Only one
    /// military unit stands on a hex, so "the next free ground outward" is
    /// the whole rule.
    ///
    /// Which tiles count as "outward" is the one thing the element changes. A
    /// column forms on dry ground and a squadron forms on open water, so the
    /// search is filtered to the element the roster can actually stand on —
    /// `is_passable` alone would seat a galley on a hill, since a land tile is
    /// passable to something. On the naval globe the anchor is the seat's
    /// island, so the squadron rings the shore it sails from.
    pub(super) fn deploy_battlefield_army(&mut self, pid: usize, anchor: Pos, script: MapScript) {
        let afloat = script.is_naval_battlefield();
        let mut ground: Vec<Pos> = self
            .map
            .tiles
            .keys()
            .copied()
            .filter(|pos| {
                let tile = &self.map.tiles[pos];
                self.rules.is_passable(tile) && self.rules.is_water(tile) == afloat
            })
            .collect();
        ground.sort_by_key_shared(|pos| (self.wdist(anchor, *pos), *pos));
        let mut cursor = 0;
        for kind in Self::battlefield_army(self.map.tiles.len(), script) {
            while ground
                .get(cursor)
                .is_some_and(|pos| !self.unit_ids_at(*pos).is_empty())
            {
                cursor += 1;
            }
            let Some(pos) = ground.get(cursor).copied() else {
                // The arena ran out of ground. Every offered size has room for
                // its own roster several times over, so this is a floor under
                // a hand-built field rather than a case the mode reaches.
                break;
            };
            cursor += 1;
            // Whatever this civilization fields in that unit's place, which
            // with unique units switched off is the stock unit itself. Only
            // the replacements reach the opening roster: a unique that
            // replaces nothing — Sumeria's War Cart, Egypt's Maryannu Chariot
            // Archer — is an addition to a build menu in the shipped rules
            // rather than a substitution, and stays one here.
            let kind = self.player_unit_replacement(pid, Name::new(kind));
            self.spawn_unit(kind.as_str(), pid, pos);
        }
    }

    /// Set out one side's fleet for the Trafalgar scenario.
    ///
    /// Nothing is searched for and nothing is scaled: every ship goes on the
    /// tile [`crate::trafalgar`] records her on, because the position is the
    /// thing the scenario is claiming and a deployment that drifted to the
    /// nearest free water would quietly stop being Trafalgar. The tables are
    /// held to that promise by their own tests — sixty distinct tiles, all of
    /// them open water on the chart — so a tile that is somehow occupied here
    /// is a bug in the caller rather than a case to place around, and the ship
    /// is left off rather than moved somewhere she was not.
    ///
    /// No unique-unit substitution: `TacticsRules::for_script` switches uniques
    /// off for every scenario, and a Sea Dog in Nelson's line would be a claim
    /// about England that this battle is not making.
    ///
    /// Each ship is granted the promotions her rate is worth — see
    /// `trafalgar::rate_promotions`, which is where that ladder is argued.
    /// Granted at setup rather than earned, which is the only difference
    /// between this and a veteran unit; the engine reads a promotion off the
    /// unit and never asks how it got there.
    fn deploy_trafalgar_fleet(&mut self, pid: usize) {
        for ship in crate::trafalgar::fleet(pid) {
            let pos = crate::hex::offset_to_axial(ship.at.0, ship.at.1);
            debug_assert!(
                self.map
                    .get(pos)
                    .is_some_and(|tile| self.rules.is_water(tile)),
                "{} was ordered onto ({}, {}), which is not water",
                ship.name,
                ship.at.0,
                ship.at.1
            );
            if self.map.get(pos).is_none() || !self.unit_ids_at(pos).is_empty() {
                continue;
            }
            let uid = self.spawn_unit(crate::trafalgar::SHIP_OF_THE_LINE, pid, pos);
            let promotions = crate::trafalgar::rate_promotions(ship.guns);
            let unit = self.units.get_mut(&uid).unwrap();
            unit.promotions
                .extend(promotions.iter().map(|name| Name::new(name)));
            // A unit's level is what its promotion count has bought, so the
            // two are set together rather than left to disagree on the HUD.
            unit.level = 1 + promotions.len() as i32;
            // The flag officer aboard, if any: every flagship is better
            // handled, and a good enough admiral is worth a fighting tier as
            // well. `trafalgar::admiral_formation` argues where that line sits.
            if ship.stars > 0 {
                unit.bonus_moves += crate::trafalgar::ADMIRAL_MOVEMENT_BONUS;
                unit.formation = crate::trafalgar::admiral_formation(ship.stars);
            }
        }
    }

    /// Deploy a catalogue scenario's compact order of battle around its fixed
    /// chart anchor.  The scenario data names real ruleset units, so the
    /// briefing and the opening board agree even though the engine compresses
    /// a regiment, squadron, or carrier group into one Civ-style unit.
    fn deploy_historical_scenario(&mut self, pid: usize, anchor: Pos) {
        let Some(units) = crate::historical_scenarios::force_units(self.map_script, pid) else {
            return;
        };
        // Along the line this side actually formed on, where the battle's own
        // chart draws one: an army that stood in a line should open in a line,
        // not in a clump around one tile. `front_tiles` orders the ground
        // along the front first and away from it second, and the plan names
        // the historically decisive wing first, so the order of battle fills
        // from that wing outward. A force with both feet and keels — an
        // amphibious landing — needs both elements ordered, so each is asked
        // for separately and the unit's own domain picks between them.
        let plan = crate::historical_scenarios::by_script(self.map_script)
            .and_then(|scenario| crate::historical_terrain::by_id(scenario.id));
        let line = |water: bool| {
            plan.map(|plan| crate::historical_terrain::front_tiles(&self.map, plan, pid, water))
        };
        let (ashore, afloat) = (line(false), line(true));
        let mut ground: Vec<Pos> = self.map.tiles.keys().copied().collect();
        ground.sort_by_key_shared(|position| (self.wdist(anchor, *position), *position));
        for kind in units {
            let Some(spec) = self.rules.units.get(kind) else {
                continue;
            };
            let wants_water = spec.domain.as_deref() == Some("sea");
            let standing = if wants_water { &afloat } else { &ashore };
            let open = |position: &Pos| {
                self.map.get(*position).is_some_and(|tile| {
                    self.rules.is_passable(tile)
                        && self.rules.is_water(tile) == wants_water
                        && self.unit_ids_at(*position).is_empty()
                })
            };
            // The front first; the anchor's own neighbourhood is the fallback
            // for a piece the drawn line has no room for, and for the charts
            // that carry their own deployment (Trafalgar).
            let position = standing
                .as_ref()
                .and_then(|line| line.iter().copied().find(open))
                .or_else(|| ground.iter().copied().find(open));
            if let Some(position) = position {
                self.spawn_unit(kind, pid, position);
            }
        }
    }
}
