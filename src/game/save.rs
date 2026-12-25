//! What a saved game holds, how it is loaded, and how an old save is brought up to date.
//!
//! [`Game`] is saved as a [`GameSer`]. A saved field stands in the struct and in both
//! conversions. A loaded game starts from the board a new one starts from, so what is not
//! saved needs nothing here.
//!
//! A field added later has a default, so that an older save still loads. Where the default
//! is not the answer, a step at the end of loading works it out.

use super::*;

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct GameSer {
    seed: u64,
    /// The concrete Future-era graph rolled at setup. Old saves did not carry
    /// it and deterministically regenerate from their seed; new saves keep it
    /// so an engine update cannot reroll a match in progress.
    #[serde(default)]
    future_tree_layout: Option<FutureTreeLayout>,
    /// Native revealed prerequisites are observations, not a new generated
    /// two-column layout. Keep them separate so partial revelations round-trip.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    host_research_prerequisites: BTreeMap<Name, Vec<Name>>,
    /// Zero means the save predates persistent last-seen snapshots. Current
    /// saves must load their memories verbatim so deserialization is pure.
    #[serde(default)]
    visibility_memory_version: u8,
    #[serde(default = "default_difficulty")]
    difficulty: String,
    #[serde(default = "default_barbarian_difficulty")]
    barbarian_difficulty: String,
    #[serde(default = "default_speed")]
    speed: String,
    #[serde(default)]
    human_seats: BTreeSet<usize>,
    #[serde(default)]
    handicap_exempt: BTreeSet<usize>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    seat_cheat_levels: BTreeMap<usize, usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ai_yield_rung: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ai_space_project_cost_pct: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ai_late_science_pct: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ai_yield_curve: Option<RivalYieldCurve>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ai_space_tech_floor: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ai_luxury_sale_pct: Option<u32>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    ai_leaves_the_statue: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ai_statue_opens: Option<u32>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    ai_contests_diplomacy: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ai_theological_attack_pct: Option<(u8, u8)>,
    #[serde(default)]
    events: Vec<Event>,
    #[serde(default)]
    base_ruleset: BaseRuleset,
    /// Absent in saves written before a game could open anywhere but the
    /// Ancient era, which is exactly what the default is.
    #[serde(default)]
    start_era: usize,
    /// Absent in saves written before the Future Era was a choice, all of
    /// which were played on the classic one.
    #[serde(default)]
    future_era: FutureEra,
    /// Absent in saves written before turn structure was a choice, all of
    /// which were sequential.
    #[serde(default)]
    turn_structure: TurnStructure,
    /// Absent in every classic save, and in a modified one that has not been
    /// rolled yet.
    #[serde(default)]
    moon_deposits: BTreeMap<Name, f64>,
    #[serde(default)]
    map_script: MapScript,
    #[serde(default)]
    leader_pool: LeaderPool,
    /// Absent in saves written before the poles became a choice, which were
    /// all rolled with them.
    #[serde(default)]
    map_poles: MapPoles,
    /// Written only where it is not Standard, which is what every save
    /// without it was rolled on.
    #[serde(default, skip_serializing_if = "StartPosition::is_standard")]
    start_position: StartPosition,
    #[serde(default, skip_serializing_if = "WorldAge::is_standard")]
    world_age: WorldAge,
    #[serde(default)]
    game_speed: GameSpeed,
    #[serde(default)]
    mods: Vec<String>,
    max_turns: u32,
    turn: u32,
    current: usize,
    winner: Option<usize>,
    victory_type: Option<String>,
    #[serde(default)]
    decided: Option<Decided>,
    #[serde(default)]
    victory_conditions: VictoryConditions,
    #[serde(default)]
    mercy_rule: Option<f64>,
    #[serde(default)]
    mercy_lanes: Vec<String>,
    #[serde(default)]
    required_victory_types: usize,
    #[serde(default)]
    tactics: TacticsRules,
    #[serde(default)]
    arena_flags: BTreeMap<usize, Pos>,
    #[serde(default)]
    victories_won: BTreeMap<usize, BTreeSet<String>>,
    next_id: u32,
    rng: Rng,
    at_war: Vec<(usize, usize)>,
    #[serde(default)]
    observed_military_power: BTreeMap<usize, f64>,
    #[serde(default)]
    host_unit_facts: BTreeMap<u32, HostUnitFacts>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    host_inbound_spy_posts: BTreeSet<u32>,
    #[serde(default)]
    host_maintenance: BTreeMap<usize, HostMaintenance>,
    #[serde(default)]
    observed_score: BTreeMap<usize, i64>,
    #[serde(default)]
    observed_rival_wars: BTreeSet<(usize, usize)>,
    #[serde(default)]
    observed_person_rivals: BTreeSet<usize>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    observed_rival_cards: BTreeSet<(usize, PreviewedCard)>,
    #[serde(default)]
    observed_fellow_seats: BTreeSet<usize>,
    #[serde(default)]
    observed_city_palaces: BTreeMap<u32, bool>,
    #[serde(default)]
    observed_city_religion_markers: BTreeSet<u32>,
    #[serde(default)]
    observed_city_faiths: BTreeMap<u32, Vec<ObservedCityFaith>>,
    #[serde(default)]
    observed_strategic_income_adjustments: BTreeMap<usize, BTreeMap<Name, f64>>,
    #[serde(default)]
    observed_trade_capacity: BTreeMap<usize, i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    observed_spy_capacity: Option<i64>,
    #[serde(default)]
    observed_leader_types: BTreeMap<usize, String>,
    #[serde(default)]
    observed_yield_adjustments: BTreeMap<usize, crate::rules::Yields>,
    #[serde(default)]
    observed_public_empire_stats: BTreeMap<usize, ObservedPublicEmpireStats>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    unseen_city_owners: BTreeSet<usize>,
    #[serde(default)]
    observed_majority_religion: BTreeMap<usize, String>,
    /// A list, not a map: JSON cannot key an object by a tuple.
    #[serde(default)]
    observed_visiting_tourists: Vec<((usize, usize), i64)>,
    #[serde(default)]
    observed_city_yield_adjustments: BTreeMap<u32, crate::rules::Yields>,
    #[serde(default)]
    observed_city_amenity_adjustments: BTreeMap<u32, i64>,
    /// A list, not a map: JSON cannot key an object by a tuple.
    #[serde(default)]
    observed_luxury_adjustments: Vec<((usize, Name), i32)>,
    #[serde(default)]
    observed_city_housing_adjustments: BTreeMap<u32, f64>,
    /// A list, not a map: JSON cannot key an object by a tuple.
    #[serde(default)]
    observed_tile_yield_adjustments: Vec<(Pos, crate::rules::Yields)>,
    #[serde(default)]
    observed_route_posts: Vec<((u32, u32), (i64, i64))>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    great_commanders: Vec<GreatCommander>,
    #[serde(default)]
    observed_great_work_housing: Option<BTreeMap<u32, BTreeMap<String, usize>>>,
    #[serde(default)]
    observed_route_yields: Vec<((u32, u32), crate::rules::Yields)>,
    #[serde(default)]
    observed_incoming_route_deltas: BTreeMap<u32, (i64, i64)>,
    #[serde(default)]
    observed_route_options: Vec<((u32, u32), crate::rules::Yields)>,
    #[serde(default)]
    observed_appeal: Vec<(Pos, i32)>,
    #[serde(default)]
    observed_fresh_water: Vec<(Pos, bool)>,
    #[serde(default)]
    observed_tourism_per_turn: Vec<(usize, f64)>,
    #[serde(default)]
    observed_climate: Option<ObservedClimate>,
    #[serde(default)]
    observed_city_worked_tiles: BTreeMap<u32, Vec<Pos>>,
    #[serde(default)]
    observed_city_specialists: BTreeMap<u32, Vec<String>>,
    #[serde(default)]
    observed_city_loyalty_per_turn: BTreeMap<u32, f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    observed_settlement_loyalty: Option<NativeSettlementPressure>,
    #[serde(default)]
    observed_city_strength: BTreeMap<u32, f64>,
    #[serde(default)]
    observed_city_ranged_strength: BTreeMap<u32, f64>,
    #[serde(default)]
    observed_city_max_wall_hp: BTreeMap<u32, i32>,
    #[serde(default)]
    peace_treaties: Vec<((usize, usize), u32)>,
    #[serde(default)]
    wars: Vec<((usize, usize), WarRecord)>,
    #[serde(default)]
    concluded_wars: Vec<WarRecord>,
    #[serde(default)]
    nuclear_strikes: Vec<NuclearStrike>,
    #[serde(default)]
    turn_stats: Vec<TurnStats>,
    #[serde(default)]
    unit_move_trails: Vec<UnitMoveTrail>,
    #[serde(default)]
    barb_pid: Option<usize>,
    #[serde(default)]
    barb_camps: Vec<(Pos, u32)>,
    #[serde(default)]
    barb_naval_camps: Vec<Pos>,
    #[serde(default)]
    barb_camp_guards: Vec<(Pos, u32)>,
    #[serde(default)]
    barb_scout_homes: BTreeMap<u32, Pos>,
    #[serde(default)]
    barb_raider_homes: BTreeMap<u32, Pos>,
    #[serde(default)]
    barb_scout_targets: BTreeMap<u32, Pos>,
    #[serde(default)]
    barb_camp_targets: Vec<(Pos, Pos)>,
    #[serde(default)]
    barb_alerted_until: Vec<(Pos, u32)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    barb_raid_stages: Vec<(Pos, BarbRaidStage)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    barb_boldness: Vec<(Pos, i32)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    barb_next_recruit: Vec<(Pos, u32)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    barb_camp_sites: Vec<(Pos, u32)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    antiquities: Vec<(Pos, Antiquity)>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    antiquities_laid: bool,
    #[serde(default)]
    routes: Vec<TradeRoute>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    route_ways: Vec<RouteWay>,
    #[serde(default)]
    world_era: usize,
    #[serde(default)]
    world_era_since: u32,
    #[serde(default)]
    world_era_countdown_end: Option<u32>,
    #[serde(default)]
    climate_phase: u8,
    #[serde(default)]
    forest_at_start: u32,
    #[serde(default)]
    deforestation_points: i32,
    #[serde(default)]
    deforestation_turns: u32,
    #[serde(default)]
    meteor_strikes: u32,
    #[serde(default = "default_disaster_intensity")]
    disaster_intensity: u8,
    #[serde(
        default = "default_disaster_frequency",
        skip_serializing_if = "is_default_disaster_frequency"
    )]
    disaster_frequency: f64,
    #[serde(default)]
    game_modes: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "disasters::no_disaster_yet")]
    disaster_sites: DisasterSites,
    #[serde(default)]
    storms: Vec<Storm>,
    #[serde(default)]
    droughts: Vec<Drought>,
    #[serde(default)]
    fires: Vec<Fire>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    black_swans: Vec<BlackSwan>,
    #[serde(default)]
    retired_great_people: BTreeSet<String>,
    #[serde(default)]
    great_person_offer_costs: BTreeMap<String, f64>,
    #[serde(default)]
    pending_deals: Vec<DiplomaticDeal>,
    #[serde(default)]
    active_trade_deals: Vec<ActiveTradeDeal>,
    #[serde(default = "one_u32")]
    next_deal_id: u32,
    #[serde(default)]
    congress: Option<CongressSession>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    next_regular_congress: Option<u32>,
    #[serde(default)]
    active_congress_effects: Vec<CongressEffect>,
    #[serde(default)]
    host_competitions: Vec<HostCompetition>,
    #[serde(default)]
    competition: Option<Competition>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    aid_requests: Vec<Competition>,
    #[serde(default)]
    competition_lockout_until: BTreeMap<String, u32>,
    #[serde(default)]
    native_competitions: bool,
    #[serde(default)]
    last_special_session: u32,
    #[serde(default)]
    pending_emergencies: Vec<EmergencyProposal>,
    #[serde(default)]
    active_emergencies: Vec<Emergency>,
    map: WorldMap,
    players: Vec<Player>,
    units: Vec<Unit>,
    #[serde(default)]
    spies: Vec<Spy>,
    cities: Vec<City>,
}

fn default_disaster_intensity() -> u8 {
    DEFAULT_DISASTER_INTENSITY
}

fn default_disaster_frequency() -> f64 {
    DEFAULT_DISASTER_FREQUENCY
}

fn is_default_disaster_frequency(frequency: &f64) -> bool {
    *frequency == DEFAULT_DISASTER_FREQUENCY
}

fn one_u32() -> u32 {
    1
}

impl From<GameSer> for Game {
    fn from(s: GameSer) -> Game {
        let has_remembered_tiles = s.visibility_memory_version > 0;
        let rules = saved_rules(&s);
        let game_speed = saved_speed(&s);
        // The board every game starts from holds what a save leaves out: the caches,
        // the settings of a search, and the host's answers of one turn. Below stands
        // each saved field, which `every_saved_field_is_loaded` checks.
        let options = GameOptions::new(
            s.players.len(),
            s.map.width,
            s.map.height,
            s.seed,
            s.max_turns,
            0,
        );
        let mut g = Game {
            seed: s.seed,
            difficulty: s.difficulty,
            barbarian_difficulty: s.barbarian_difficulty,
            speed: game_speed.id().to_string(),
            human_seats: s.human_seats,
            handicap_exempt: s.handicap_exempt,
            seat_cheat_levels: s.seat_cheat_levels,
            ai_yield_rung: s.ai_yield_rung,
            ai_space_project_cost_pct: s.ai_space_project_cost_pct,
            ai_late_science_pct: s.ai_late_science_pct,
            ai_yield_curve: s.ai_yield_curve,
            ai_space_tech_floor: s.ai_space_tech_floor,
            ai_luxury_sale_pct: s.ai_luxury_sale_pct,
            ai_leaves_the_statue: s.ai_leaves_the_statue,
            ai_statue_opens: s.ai_statue_opens,
            ai_contests_diplomacy: s.ai_contests_diplomacy,
            ai_theological_attack_pct: s.ai_theological_attack_pct,
            mods: s.mods,
            base_ruleset: s.base_ruleset,
            start_era: s.start_era,
            future_era: s.future_era,
            turn_structure: s.turn_structure,
            moon_deposits: s.moon_deposits.into(),
            map_script: s.map_script,
            leader_pool: s.leader_pool.available_or_default(),
            map_poles: s.map_poles,
            start_position: s.start_position,
            world_age: s.world_age,
            game_speed,
            max_turns: s.max_turns,
            turn: s.turn,
            current: s.current,
            winner: s.winner,
            victory_type: s.victory_type,
            decided: s.decided,
            victory_conditions: s.victory_conditions,
            mercy_rule: s.mercy_rule,
            mercy_lanes: s.mercy_lanes,
            required_victory_types: s.required_victory_types,
            tactics: s.tactics,
            arena_flags: s.arena_flags.into(),
            victories_won: s.victories_won.into(),
            next_id: s.next_id,
            players: s.players.into(),
            units: s.units.into_iter().map(|u| (u.id, u)).collect(),
            spies: s.spies.into_iter().map(|spy| (spy.id, spy)).collect(),
            cities: s.cities.into_iter().map(|c| (c.id, c)).collect(),
            at_war: s.at_war.into_iter().collect(),
            peace_treaties: s.peace_treaties.into_iter().collect(),
            wars: s.wars.into_iter().collect(),
            chronicle: Chronicle {
                events: s.events.into(),
                siege: SiegeCensus::default(),
                disasters: DisasterCensus::default(),
                concluded_wars: Arc::new(s.concluded_wars),
                nuclear_strikes: Arc::new(s.nuclear_strikes),
                turn_stats: Arc::new(s.turn_stats),
                unit_move_trails: Arc::new(UnitMoveTrails::from_vec(s.unit_move_trails)),
            },
            barb_pid: s.barb_pid,
            barb_camps: s.barb_camps.into_iter().collect(),
            barb_naval_camps: s.barb_naval_camps.into_iter().collect(),
            barb_camp_guards: s.barb_camp_guards.into_iter().collect(),
            barb_scout_homes: s.barb_scout_homes.into(),
            barb_raider_homes: s.barb_raider_homes.into(),
            barb_scout_targets: s.barb_scout_targets.into(),
            barb_camp_targets: s.barb_camp_targets.into_iter().collect(),
            barb_alerted_until: s.barb_alerted_until.into_iter().collect(),
            barb_raid_stages: s.barb_raid_stages.into_iter().collect(),
            barb_boldness: s.barb_boldness.into_iter().collect(),
            barb_next_recruit: s.barb_next_recruit.into_iter().collect(),
            barb_camp_sites: s.barb_camp_sites.into_iter().collect(),
            antiquities: s.antiquities.into_iter().collect(),
            antiquities_laid: s.antiquities_laid,
            routes: s.routes,
            route_ways: s.route_ways,
            world_era: s.world_era,
            world_era_since: s.world_era_since,
            world_era_countdown_end: s.world_era_countdown_end,
            climate_phase: s.climate_phase,
            forest_at_start: s.forest_at_start,
            deforestation_points: s.deforestation_points,
            deforestation_turns: s.deforestation_turns,
            meteor_strikes: s.meteor_strikes,
            disaster_intensity: s.disaster_intensity,
            disaster_frequency: s.disaster_frequency,
            game_modes: s.game_modes.into(),
            disaster_sites: s.disaster_sites,
            storms: s.storms,
            droughts: s.droughts,
            fires: s.fires,
            black_swans: s.black_swans,
            retired_great_people: s.retired_great_people.into(),
            great_person_offer_costs: s.great_person_offer_costs.into(),
            pending_deals: s.pending_deals,
            active_trade_deals: s.active_trade_deals,
            next_deal_id: s.next_deal_id,
            congress: s.congress,
            next_regular_congress: s.next_regular_congress,
            active_congress_effects: s.active_congress_effects,
            competition: s.competition,
            aid_requests: s.aid_requests,
            competition_lockout_until: s.competition_lockout_until.into(),
            native_competitions: s.native_competitions,
            last_special_session: s.last_special_session,
            pending_emergencies: s.pending_emergencies,
            active_emergencies: s.active_emergencies,
            host: Arc::new(HostMirror {
                observed_military_power: Arc::new(s.observed_military_power),
                host_unit_facts: Arc::new(s.host_unit_facts),
                host_inbound_spy_posts: Arc::new(s.host_inbound_spy_posts),
                host_maintenance: Arc::new(s.host_maintenance),
                observed_score: Arc::new(s.observed_score),
                observed_rival_wars: Arc::new(s.observed_rival_wars),
                observed_person_rivals: Arc::new(s.observed_person_rivals),
                observed_rival_cards: Arc::new(s.observed_rival_cards),
                observed_fellow_seats: Arc::new(s.observed_fellow_seats),
                observed_city_palaces: Arc::new(s.observed_city_palaces),
                observed_city_religion_markers: Arc::new(s.observed_city_religion_markers),
                observed_city_faiths: Arc::new(s.observed_city_faiths),
                observed_strategic_income_adjustments: Arc::new(
                    s.observed_strategic_income_adjustments,
                ),
                observed_trade_capacity: Arc::new(s.observed_trade_capacity),
                observed_spy_capacity: s.observed_spy_capacity,
                observed_leader_types: Arc::new(s.observed_leader_types),
                observed_yield_adjustments: Arc::new(s.observed_yield_adjustments),
                observed_public_empire_stats: Arc::new(s.observed_public_empire_stats),
                unseen_city_owners: s.unseen_city_owners,
                observed_majority_religion: Arc::new(s.observed_majority_religion),
                observed_visiting_tourists: Arc::new(
                    s.observed_visiting_tourists.into_iter().collect(),
                ),
                observed_city_yield_adjustments: Arc::new(s.observed_city_yield_adjustments),
                observed_city_amenity_adjustments: Arc::new(s.observed_city_amenity_adjustments),
                observed_luxury_adjustments: Arc::new(
                    s.observed_luxury_adjustments.into_iter().collect(),
                ),
                observed_city_housing_adjustments: Arc::new(s.observed_city_housing_adjustments),
                observed_tile_yield_adjustments: Arc::new(
                    s.observed_tile_yield_adjustments.into_iter().collect(),
                ),
                observed_route_posts: Arc::new(s.observed_route_posts.into_iter().collect()),
                great_commanders: Arc::new(s.great_commanders),
                observed_great_work_housing: s.observed_great_work_housing.map(Arc::new),
                observed_route_yields: Arc::new(s.observed_route_yields.into_iter().collect()),
                observed_incoming_route_deltas: Arc::new(s.observed_incoming_route_deltas),
                observed_route_options: Arc::new(s.observed_route_options.into_iter().collect()),
                observed_appeal: Arc::new(s.observed_appeal.into_iter().collect()),
                observed_fresh_water: Arc::new(s.observed_fresh_water.into_iter().collect()),
                observed_tourism_per_turn: Arc::new(
                    s.observed_tourism_per_turn.into_iter().collect(),
                ),
                observed_climate: s.observed_climate,
                observed_city_worked_tiles: Arc::new(s.observed_city_worked_tiles),
                observed_city_specialists: Arc::new(s.observed_city_specialists),
                observed_city_loyalty_per_turn: Arc::new(s.observed_city_loyalty_per_turn),
                observed_settlement_loyalty: s.observed_settlement_loyalty.map(Arc::new),
                observed_city_strength: Arc::new(s.observed_city_strength),
                observed_city_ranged_strength: Arc::new(s.observed_city_ranged_strength),
                observed_city_max_wall_hp: Arc::new(s.observed_city_max_wall_hp),
                host_competitions: Arc::new(s.host_competitions),
                // Not carried in a save: host refusals are rebuilt from the run's event
                // log on every reconstruction, so a stale copy would only mislead.
                ..HostMirror::default()
            }),
            ..options.empty_board(rules, s.map, s.rng)
        };
        g.set_host_research_prerequisites(s.host_research_prerequisites)
            .unwrap_or_else(|error| panic!("invalid saved native research prerequisites: {error}"));
        // Saves from before the two-stage Loyalty model have no Free Cities
        // seat. Appending it preserves every existing player id.
        g.ensure_free_city_player();
        g.index_positions();
        g.fill_in_city_defenses();
        g.fill_in_units();
        g.migrate_favor();
        g.migrate_governors();
        g.refresh_great_person_offers();
        if !has_remembered_tiles && !crate::mutant(16) {
            // Such a save knows which tiles were explored, but not how they looked. The
            // loaded world says that once.
            g.backfill_visibility_memory();
            g.refresh_all_visibility();
        }
        if !crate::mutant(18) { g.repair_legacy_war_log(); }
        g
    }
}

/// The rules the game was played by, with the technologies and civics its own seed drew.
fn saved_rules(s: &GameSer) -> Arc<Rules> {
    let mut rules = Rules::for_game(s.seed, s.future_tree_layout.as_ref(), s.future_era);
    if s.map.tiles.values().any(|tile| tile.terrain == "unknown" && !crate::mutant(3)) {
        // Mirror-only terrain is injected after normal ruleset loading so it
        // survives a save round trip without changing the audited fingerprint.
        Arc::make_mut(&mut rules).enable_unknown_terrain();
    }
    let majors = s.players.iter().filter(|player| player.is_major());
    let civs: Vec<String> = majors.map(|player| player.civ.clone()).collect();
    if civs
        .iter()
        .any(|civ| !leader_roster::uses_civ6_mechanics(civ) && !crate::mutant(17))
    {
        leader_roster::install_neutral_identities(Arc::make_mut(&mut rules), &civs);
    }
    rules
}

/// Both speed representations exist for save compatibility. Prefer an explicit ruleset
/// speed, except when loading an older map-script save whose absent string field defaulted
/// to Standard.
fn saved_speed(s: &GameSer) -> GameSpeed {
    if s.speed == "standard" {
        return if crate::mutant(1) { GameSpeed::Standard } else { s.game_speed };
    }
    GameSpeed::from_id(&s.speed).unwrap_or(if crate::mutant(2) { GameSpeed::Standard } else { s.game_speed })
}

impl Game {
    /// Who stands where, which a save leaves out.
    fn index_positions(&mut self) {
        for unit in self.units.values() {
            if !crate::mutant(4) { self.occ.push(&self.map.tiles, unit.pos, unit.id); }
        }
        for city in self.cities.values() {
            if !crate::mutant(5) { self.city_by_pos.insert(&self.map.tiles, city.pos, city.id); }
        }
    }

    /// Saves from before Walls, Encampments and the other forts had a strength of their own
    /// load them whole.
    fn fill_in_city_defenses(&mut self) {
        for cid in self.cities.keys().copied().collect::<Vec<_>>() {
            let city = &self.cities[&cid];
            let max = self.city_max_wall_hp(city);
            let has_encampment = self.city_has_district_family(city, crate::name!("encampment"));
            let city = self.cities.get_mut(&cid).unwrap();
            if city.wall_hp < 0 && !crate::mutant(6) {
                city.wall_hp = max;
            }
            if has_encampment || crate::mutant(7) {
                if city.encampment_hp <= 0 && (!city.encampment_pillaged || crate::mutant(8)) {
                    city.encampment_hp = 100;
                }
                if city.encampment_wall_hp < 0 && !crate::mutant(9) {
                    city.encampment_wall_hp = max;
                }
            }
            if !crate::mutant(10) { self.restore_other_defending_districts(cid); }
        }
    }

    fn fill_in_units(&mut self) {
        for uid in self.units.keys().copied().collect::<Vec<_>>() {
            let max_attacks = self.unit_max_attacks(uid);
            let unit = self.units.get_mut(&uid).unwrap();
            // Missing legacy fields already deserialize through `one_attack`.
            // Preserve a real mid-turn zero so save/load cannot restore an
            // attack that the unit has already spent.
            unit.attacks_left = unit.attacks_left.clamp(if crate::mutant(11) { 1.min(max_attacks) } else { 0 }, max_attacks);
            if !crate::mutant(12) && unit.religion.is_none() && self.rules.units[unit.kind].class == "religious" {
                unit.religion = self.players[unit.owner].religion.clone();
            }
        }
    }

    /// Favor lived in the generic counter map in pre-trade saves. Migrate it once into the
    /// typed balance used by Congress and diplomatic trades without changing the save format
    /// version.
    ///
    /// Only a save with no favor field qualifies: the engine still adds every grant to
    /// `counters["diplomatic_favor"]`, so it is a lifetime total, and treating a spent balance
    /// of exactly zero as "never migrated" handed a seat back everything it had ever earned
    /// (seen by the core-state probe, #5749).
    fn migrate_favor(&mut self) {
        for player in self.players.iter_mut() {
            if player.diplomatic_favor.is_nan() || (player.diplomatic_favor == 0.0 && crate::mutant(13)) {
                let earned = player.counters.get("diplomatic_favor").copied();
                player.diplomatic_favor = earned.unwrap_or(0).max(0) as f64;
            }
        }
    }

    /// Saves from before Governors had names list only the cities they sit in.
    fn migrate_governors(&mut self) {
        let governors: Vec<Name> = self.rules.governors.keys().cloned().collect();
        for player in self.players.iter_mut() {
            if crate::mutant(14) || !player.governor_roster.is_empty() || player.governors.is_empty() {
                continue;
            }
            for (governor, city) in governors.iter().zip(player.governors.iter().copied()) {
                player.governor_roster.insert(
                    governor.to_string(),
                    GovernorState {
                        city: Some(city),
                        assigned_turn: 0,
                        disabled_until: 0,
                        promotions: BTreeSet::new(),
                    },
                );
            }
            if !crate::mutant(15) { player.governor_titles_spent = player.governor_roster.len(); }
        }
    }
}

impl From<Game> for GameSer {
    fn from(g: Game) -> GameSer {
        let host_research_prerequisites = g.host_research_prerequisites();
        let future_tree_layout = g
            .host_research_base_rules
            .as_ref()
            .unwrap_or(&g.rules)
            .future_tree_layout();
        let host = Arc::unwrap_or_clone(g.host);
        GameSer {
            seed: g.seed,
            future_tree_layout: Some(future_tree_layout),
            host_research_prerequisites,
            visibility_memory_version: 1,
            difficulty: g.difficulty,
            barbarian_difficulty: g.barbarian_difficulty,
            // `game_speed` is the live, typed setting used by every rules
            // calculation.  Keep the compatibility string in lockstep so a
            // save cannot preserve two conflicting speeds.
            speed: g.game_speed.id().to_string(),
            human_seats: g.human_seats,
            handicap_exempt: g.handicap_exempt,
            seat_cheat_levels: g.seat_cheat_levels,
            ai_yield_rung: g.ai_yield_rung,
            ai_space_project_cost_pct: g.ai_space_project_cost_pct,
            ai_late_science_pct: g.ai_late_science_pct,
            ai_yield_curve: g.ai_yield_curve,
            ai_space_tech_floor: g.ai_space_tech_floor,
            ai_luxury_sale_pct: g.ai_luxury_sale_pct,
            ai_leaves_the_statue: g.ai_leaves_the_statue,
            ai_statue_opens: g.ai_statue_opens,
            ai_contests_diplomacy: g.ai_contests_diplomacy,
            ai_theological_attack_pct: g.ai_theological_attack_pct,
            mods: g.mods,
            events: g.chronicle.events.into(),
            base_ruleset: g.base_ruleset,
            start_era: g.start_era,
            future_era: g.future_era,
            turn_structure: g.turn_structure,
            moon_deposits: g.moon_deposits.into_inner(),
            map_script: g.map_script,
            leader_pool: g.leader_pool,
            map_poles: g.map_poles,
            start_position: g.start_position,
            world_age: g.world_age,
            game_speed: g.game_speed,
            max_turns: g.max_turns,
            turn: g.turn,
            current: g.current,
            winner: g.winner,
            victory_type: g.victory_type,
            decided: g.decided,
            victory_conditions: g.victory_conditions,
            mercy_rule: g.mercy_rule,
            mercy_lanes: g.mercy_lanes,
            required_victory_types: g.required_victory_types,
            tactics: g.tactics,
            arena_flags: g.arena_flags.into_inner(),
            victories_won: g.victories_won.into_inner(),
            next_id: g.next_id,
            rng: g.rng,
            at_war: g.at_war.into_iter().collect(),
            observed_military_power: Arc::unwrap_or_clone(host.observed_military_power),
            host_unit_facts: Arc::unwrap_or_clone(host.host_unit_facts),
            host_inbound_spy_posts: Arc::unwrap_or_clone(host.host_inbound_spy_posts),
            host_maintenance: Arc::unwrap_or_clone(host.host_maintenance),
            observed_score: Arc::unwrap_or_clone(host.observed_score),
            observed_rival_wars: Arc::unwrap_or_clone(host.observed_rival_wars),
            observed_person_rivals: Arc::unwrap_or_clone(host.observed_person_rivals),
            observed_rival_cards: Arc::unwrap_or_clone(host.observed_rival_cards),
            observed_fellow_seats: Arc::unwrap_or_clone(host.observed_fellow_seats),
            observed_city_palaces: Arc::unwrap_or_clone(host.observed_city_palaces),
            observed_city_religion_markers: Arc::unwrap_or_clone(
                host.observed_city_religion_markers,
            ),
            observed_city_faiths: Arc::unwrap_or_clone(host.observed_city_faiths),
            observed_strategic_income_adjustments: Arc::unwrap_or_clone(
                host.observed_strategic_income_adjustments,
            ),
            observed_trade_capacity: Arc::unwrap_or_clone(host.observed_trade_capacity),
            observed_spy_capacity: host.observed_spy_capacity,
            observed_leader_types: Arc::unwrap_or_clone(host.observed_leader_types),
            observed_yield_adjustments: Arc::unwrap_or_clone(host.observed_yield_adjustments),
            observed_public_empire_stats: Arc::unwrap_or_clone(host.observed_public_empire_stats),
            unseen_city_owners: host.unseen_city_owners,
            observed_majority_religion: Arc::unwrap_or_clone(host.observed_majority_religion),
            observed_visiting_tourists: Arc::unwrap_or_clone(host.observed_visiting_tourists)
                .into_iter()
                .collect(),
            observed_city_yield_adjustments: Arc::unwrap_or_clone(
                host.observed_city_yield_adjustments,
            ),
            observed_city_amenity_adjustments: Arc::unwrap_or_clone(
                host.observed_city_amenity_adjustments,
            ),
            observed_luxury_adjustments: Arc::unwrap_or_clone(host.observed_luxury_adjustments)
                .into_iter()
                .collect(),
            observed_city_housing_adjustments: Arc::unwrap_or_clone(
                host.observed_city_housing_adjustments,
            ),
            observed_tile_yield_adjustments: Arc::unwrap_or_clone(
                host.observed_tile_yield_adjustments,
            )
            .into_iter()
            .collect(),
            great_commanders: Arc::unwrap_or_clone(host.great_commanders),
            observed_route_posts: Arc::unwrap_or_clone(host.observed_route_posts)
                .into_iter()
                .collect(),
            observed_great_work_housing: host.observed_great_work_housing.map(Arc::unwrap_or_clone),
            observed_route_yields: Arc::unwrap_or_clone(host.observed_route_yields)
                .into_iter()
                .collect(),
            observed_incoming_route_deltas: Arc::unwrap_or_clone(
                host.observed_incoming_route_deltas,
            ),
            observed_route_options: Arc::unwrap_or_clone(host.observed_route_options)
                .into_iter()
                .collect(),
            observed_appeal: Arc::unwrap_or_clone(host.observed_appeal)
                .into_iter()
                .collect(),
            observed_fresh_water: Arc::unwrap_or_clone(host.observed_fresh_water)
                .into_iter()
                .collect(),
            observed_tourism_per_turn: Arc::unwrap_or_clone(host.observed_tourism_per_turn)
                .into_iter()
                .collect(),
            observed_climate: host.observed_climate,
            observed_city_worked_tiles: Arc::unwrap_or_clone(host.observed_city_worked_tiles),
            observed_city_specialists: Arc::unwrap_or_clone(host.observed_city_specialists),
            observed_city_loyalty_per_turn: Arc::unwrap_or_clone(
                host.observed_city_loyalty_per_turn,
            ),
            observed_settlement_loyalty: host.observed_settlement_loyalty.map(Arc::unwrap_or_clone),
            observed_city_strength: Arc::unwrap_or_clone(host.observed_city_strength),
            observed_city_ranged_strength: Arc::unwrap_or_clone(host.observed_city_ranged_strength),
            observed_city_max_wall_hp: Arc::unwrap_or_clone(host.observed_city_max_wall_hp),
            peace_treaties: g.peace_treaties.into_iter().collect(),
            wars: g.wars.into_iter().collect(),
            concluded_wars: Arc::unwrap_or_clone(g.chronicle.concluded_wars),
            nuclear_strikes: Arc::unwrap_or_clone(g.chronicle.nuclear_strikes),
            turn_stats: Arc::unwrap_or_clone(g.chronicle.turn_stats),
            unit_move_trails: Arc::unwrap_or_clone(g.chronicle.unit_move_trails).into_vec(),
            barb_pid: g.barb_pid,
            barb_camps: g.barb_camps.into_iter().collect(),
            barb_naval_camps: g.barb_naval_camps.into_iter().collect(),
            barb_camp_guards: g.barb_camp_guards.into_iter().collect(),
            barb_scout_homes: g.barb_scout_homes.into_inner(),
            barb_raider_homes: g.barb_raider_homes.into_inner(),
            barb_scout_targets: g.barb_scout_targets.into_inner(),
            barb_camp_targets: g.barb_camp_targets.into_iter().collect(),
            barb_alerted_until: g.barb_alerted_until.into_iter().collect(),
            barb_raid_stages: g.barb_raid_stages.into_iter().collect(),
            barb_boldness: g.barb_boldness.into_iter().collect(),
            barb_next_recruit: g.barb_next_recruit.into_iter().collect(),
            barb_camp_sites: g.barb_camp_sites.into_iter().collect(),
            antiquities: g.antiquities.into_iter().collect(),
            antiquities_laid: g.antiquities_laid,
            routes: g.routes,
            route_ways: g.route_ways,
            world_era: g.world_era,
            world_era_since: g.world_era_since,
            world_era_countdown_end: g.world_era_countdown_end,
            climate_phase: g.climate_phase,
            forest_at_start: g.forest_at_start,
            deforestation_points: g.deforestation_points,
            deforestation_turns: g.deforestation_turns,
            meteor_strikes: g.meteor_strikes,
            disaster_intensity: g.disaster_intensity,
            disaster_frequency: g.disaster_frequency,
            game_modes: g.game_modes.into_inner(),
            disaster_sites: g.disaster_sites,
            storms: g.storms,
            droughts: g.droughts,
            fires: g.fires,
            black_swans: g.black_swans,
            retired_great_people: g.retired_great_people.into_inner(),
            great_person_offer_costs: g.great_person_offer_costs.into_inner(),
            pending_deals: g.pending_deals,
            active_trade_deals: g.active_trade_deals,
            next_deal_id: g.next_deal_id,
            congress: g.congress,
            next_regular_congress: g.next_regular_congress,
            active_congress_effects: g.active_congress_effects,
            host_competitions: Arc::unwrap_or_clone(host.host_competitions),
            competition: g.competition,
            aid_requests: g.aid_requests,
            competition_lockout_until: g.competition_lockout_until.into_inner(),
            native_competitions: g.native_competitions,
            last_special_session: g.last_special_session,
            pending_emergencies: g.pending_emergencies,
            active_emergencies: g.active_emergencies,
            map: g.map,
            players: g.players.into(),
            units: g.units.into_values().collect(),
            spies: g.spies.into_inner().into_values().collect(),
            cities: g.cities.into_values().collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    /// A loaded game starts from [`super::GameOptions::empty_board`], so a saved
    /// field that the conversion forgets would silently load as a new game's.
    #[test]
    fn every_saved_field_is_loaded() {
        let source = include_str!("save.rs");
        let between = |opening: &str, end: &str| {
            let rest = &source[source.find(opening).expect(opening)..];
            &rest[..rest.find(end).expect(end)]
        };
        let is_name = |c: char| c == '_' || c.is_ascii_alphanumeric();
        let saved: BTreeSet<&str> = between("struct GameSer {", "\n}\n")
            .lines()
            .filter_map(|line| line.strip_prefix("    ")?.split_once(':'))
            .map(|(name, _)| name)
            .filter(|name| name.chars().all(is_name))
            .collect();
        let (loading, saving) = (
            "impl From<GameSer> for Game {",
            "impl From<Game> for GameSer {",
        );
        let loaded: BTreeSet<&str> = between(loading, saving)
            .split(|c| !is_name(c) && c != '.')
            .filter_map(|path| path.strip_prefix("s.")?.split('.').next())
            .collect();
        assert!(saved.len() > 100, "only {} saved fields found", saved.len());
        let forgotten: Vec<_> = saved.difference(&loaded).collect();
        assert!(forgotten.is_empty(), "saved, never loaded: {forgotten:?}");
    }
}
fn old_load(s: GameSer) -> Game {
        let needs_visibility_backfill = s.visibility_memory_version == 0;
        let has_unknown_terrain = s.map.tiles.values().any(|tile| tile.terrain == "unknown");
        let seated_identities: Vec<String> = s
            .players
            .iter()
            .filter(|player| player.is_major())
            .map(|player| player.civ.clone())
            .collect();
        let mut rules = Rules::for_game(s.seed, s.future_tree_layout.as_ref(), s.future_era);
        if has_unknown_terrain {
            // Mirror-only terrain is injected after normal ruleset loading so it
            // survives a save round trip without changing the audited fingerprint.
            Arc::make_mut(&mut rules).enable_unknown_terrain();
        }
        if seated_identities
            .iter()
            .any(|civ| !leader_roster::uses_civ6_mechanics(civ))
        {
            leader_roster::install_neutral_identities(
                Arc::make_mut(&mut rules),
                &seated_identities,
            );
        }
        // Both speed representations exist for save compatibility. Prefer an
        // explicit ruleset speed, except when loading an older map-script save
        // whose absent string field defaulted to Standard.
        let (speed, game_speed) = if s.speed == "standard" && s.game_speed != GameSpeed::Standard {
            (s.game_speed.id().to_string(), s.game_speed)
        } else {
            let game_speed = GameSpeed::from_id(&s.speed).unwrap_or(s.game_speed);
            (game_speed.id().to_string(), game_speed)
        };
        // The board every game starts from holds what a save leaves out: the caches,
        // the settings of a search, and the host's answers of one turn. Below stands
        // each saved field, which `every_saved_field_is_loaded` checks.
        let options = GameOptions::new(
            s.players.len(),
            s.map.width,
            s.map.height,
            s.seed,
            s.max_turns,
            0,
        );
        let mut g = Game {
            seed: s.seed,
            difficulty: s.difficulty,
            barbarian_difficulty: s.barbarian_difficulty,
            speed,
            human_seats: s.human_seats,
            handicap_exempt: s.handicap_exempt,
            seat_cheat_levels: s.seat_cheat_levels,
            ai_yield_rung: s.ai_yield_rung,
            ai_space_project_cost_pct: s.ai_space_project_cost_pct,
            ai_late_science_pct: s.ai_late_science_pct,
            ai_yield_curve: s.ai_yield_curve,
            ai_space_tech_floor: s.ai_space_tech_floor,
            ai_luxury_sale_pct: s.ai_luxury_sale_pct,
            ai_leaves_the_statue: s.ai_leaves_the_statue,
            ai_statue_opens: s.ai_statue_opens,
            ai_contests_diplomacy: s.ai_contests_diplomacy,
            ai_theological_attack_pct: s.ai_theological_attack_pct,
            mods: s.mods,
            base_ruleset: s.base_ruleset,
            start_era: s.start_era,
            future_era: s.future_era,
            turn_structure: s.turn_structure,
            moon_deposits: s.moon_deposits.into(),
            map_script: s.map_script,
            leader_pool: s.leader_pool.available_or_default(),
            map_poles: s.map_poles,
            start_position: s.start_position,
            world_age: s.world_age,
            game_speed,
            max_turns: s.max_turns,
            turn: s.turn,
            current: s.current,
            winner: s.winner,
            victory_type: s.victory_type,
            decided: s.decided,
            victory_conditions: s.victory_conditions,
            mercy_rule: s.mercy_rule,
            mercy_lanes: s.mercy_lanes,
            required_victory_types: s.required_victory_types,
            tactics: s.tactics,
            arena_flags: s.arena_flags.into(),
            victories_won: s.victories_won.into(),
            next_id: s.next_id,
            players: s.players.into(),
            units: s.units.into_iter().map(|u| (u.id, u)).collect(),
            spies: s.spies.into_iter().map(|spy| (spy.id, spy)).collect(),
            cities: s.cities.into_iter().map(|c| (c.id, c)).collect(),
            at_war: s.at_war.into_iter().collect(),
            peace_treaties: s.peace_treaties.into_iter().collect(),
            wars: s.wars.into_iter().collect(),
            chronicle: Chronicle {
                events: s.events.into(),
                siege: SiegeCensus::default(),
                disasters: DisasterCensus::default(),
                concluded_wars: Arc::new(s.concluded_wars),
                nuclear_strikes: Arc::new(s.nuclear_strikes),
                turn_stats: Arc::new(s.turn_stats),
                unit_move_trails: Arc::new(UnitMoveTrails::from_vec(s.unit_move_trails)),
            },
            barb_pid: s.barb_pid,
            barb_camps: s.barb_camps.into_iter().collect(),
            barb_naval_camps: s.barb_naval_camps.into_iter().collect(),
            barb_camp_guards: s.barb_camp_guards.into_iter().collect(),
            barb_scout_homes: s.barb_scout_homes.into(),
            barb_raider_homes: s.barb_raider_homes.into(),
            barb_scout_targets: s.barb_scout_targets.into(),
            barb_camp_targets: s.barb_camp_targets.into_iter().collect(),
            barb_alerted_until: s.barb_alerted_until.into_iter().collect(),
            barb_raid_stages: s.barb_raid_stages.into_iter().collect(),
            barb_boldness: s.barb_boldness.into_iter().collect(),
            barb_next_recruit: s.barb_next_recruit.into_iter().collect(),
            barb_camp_sites: s.barb_camp_sites.into_iter().collect(),
            antiquities: s.antiquities.into_iter().collect(),
            antiquities_laid: s.antiquities_laid,
            routes: s.routes,
            route_ways: s.route_ways,
            world_era: s.world_era,
            world_era_since: s.world_era_since,
            world_era_countdown_end: s.world_era_countdown_end,
            climate_phase: s.climate_phase,
            forest_at_start: s.forest_at_start,
            deforestation_points: s.deforestation_points,
            deforestation_turns: s.deforestation_turns,
            meteor_strikes: s.meteor_strikes,
            disaster_intensity: s.disaster_intensity,
            disaster_frequency: s.disaster_frequency,
            game_modes: s.game_modes.into(),
            disaster_sites: s.disaster_sites,
            storms: s.storms,
            droughts: s.droughts,
            fires: s.fires,
            black_swans: s.black_swans,
            retired_great_people: s.retired_great_people.into(),
            great_person_offer_costs: s.great_person_offer_costs.into(),
            pending_deals: s.pending_deals,
            active_trade_deals: s.active_trade_deals,
            next_deal_id: s.next_deal_id,
            congress: s.congress,
            next_regular_congress: s.next_regular_congress,
            active_congress_effects: s.active_congress_effects,
            competition: s.competition,
            aid_requests: s.aid_requests,
            competition_lockout_until: s.competition_lockout_until.into(),
            native_competitions: s.native_competitions,
            last_special_session: s.last_special_session,
            pending_emergencies: s.pending_emergencies,
            active_emergencies: s.active_emergencies,
            host: Arc::new(HostMirror {
                observed_military_power: Arc::new(s.observed_military_power),
                host_unit_facts: Arc::new(s.host_unit_facts),
                host_inbound_spy_posts: Arc::new(s.host_inbound_spy_posts),
                host_maintenance: Arc::new(s.host_maintenance),
                observed_score: Arc::new(s.observed_score),
                observed_rival_wars: Arc::new(s.observed_rival_wars),
                observed_person_rivals: Arc::new(s.observed_person_rivals),
                observed_rival_cards: Arc::new(s.observed_rival_cards),
                observed_fellow_seats: Arc::new(s.observed_fellow_seats),
                observed_city_palaces: Arc::new(s.observed_city_palaces),
                observed_city_religion_markers: Arc::new(s.observed_city_religion_markers),
                observed_city_faiths: Arc::new(s.observed_city_faiths),
                observed_strategic_income_adjustments: Arc::new(
                    s.observed_strategic_income_adjustments,
                ),
                observed_trade_capacity: Arc::new(s.observed_trade_capacity),
                observed_spy_capacity: s.observed_spy_capacity,
                observed_leader_types: Arc::new(s.observed_leader_types),
                observed_yield_adjustments: Arc::new(s.observed_yield_adjustments),
                observed_public_empire_stats: Arc::new(s.observed_public_empire_stats),
                unseen_city_owners: s.unseen_city_owners,
                observed_majority_religion: Arc::new(s.observed_majority_religion),
                observed_visiting_tourists: Arc::new(
                    s.observed_visiting_tourists.into_iter().collect(),
                ),
                observed_city_yield_adjustments: Arc::new(s.observed_city_yield_adjustments),
                observed_city_amenity_adjustments: Arc::new(s.observed_city_amenity_adjustments),
                observed_luxury_adjustments: Arc::new(
                    s.observed_luxury_adjustments.into_iter().collect(),
                ),
                observed_city_housing_adjustments: Arc::new(s.observed_city_housing_adjustments),
                observed_tile_yield_adjustments: Arc::new(
                    s.observed_tile_yield_adjustments.into_iter().collect(),
                ),
                observed_route_posts: Arc::new(s.observed_route_posts.into_iter().collect()),
                great_commanders: Arc::new(s.great_commanders),
                observed_great_work_housing: s.observed_great_work_housing.map(Arc::new),
                observed_route_yields: Arc::new(s.observed_route_yields.into_iter().collect()),
                observed_incoming_route_deltas: Arc::new(s.observed_incoming_route_deltas),
                observed_route_options: Arc::new(s.observed_route_options.into_iter().collect()),
                observed_appeal: Arc::new(s.observed_appeal.into_iter().collect()),
                observed_fresh_water: Arc::new(s.observed_fresh_water.into_iter().collect()),
                observed_tourism_per_turn: Arc::new(
                    s.observed_tourism_per_turn.into_iter().collect(),
                ),
                observed_climate: s.observed_climate,
                observed_city_worked_tiles: Arc::new(s.observed_city_worked_tiles),
                observed_city_specialists: Arc::new(s.observed_city_specialists),
                observed_city_loyalty_per_turn: Arc::new(s.observed_city_loyalty_per_turn),
                observed_settlement_loyalty: s.observed_settlement_loyalty.map(Arc::new),
                observed_city_strength: Arc::new(s.observed_city_strength),
                observed_city_ranged_strength: Arc::new(s.observed_city_ranged_strength),
                observed_city_max_wall_hp: Arc::new(s.observed_city_max_wall_hp),
                host_competitions: Arc::new(s.host_competitions),
                // Not carried in a save: host refusals are rebuilt from the run's event
                // log on every reconstruction, so a stale copy would only mislead.
                ..HostMirror::default()
            }),
            ..options.empty_board(rules, s.map, s.rng)
        };
        g.set_host_research_prerequisites(s.host_research_prerequisites)
            .unwrap_or_else(|error| panic!("invalid saved native research prerequisites: {error}"));
        // Saves from before the two-stage Loyalty model have no Free Cities
        // seat. Appending it preserves every existing player id.
        g.ensure_free_city_player();
        for u in g.units.values() {
            g.occ.push(&g.map.tiles, u.pos, u.id);
        }
        for c in g.cities.values() {
            g.city_by_pos.insert(&g.map.tiles, c.pos, c.id);
        }
        let legacy: Vec<u32> = g
            .cities
            .values()
            .filter(|c| c.wall_hp < 0)
            .map(|c| c.id)
            .collect();
        for cid in legacy {
            let max = g.city_max_wall_hp(&g.cities[&cid]);
            g.cities.get_mut(&cid).unwrap().wall_hp = max;
        }
        let legacy_encampments: Vec<u32> = g
            .cities
            .values()
            .filter(|c| g.city_has_district_family(c, crate::name!("encampment")))
            .map(|c| c.id)
            .collect();
        for cid in legacy_encampments {
            let max = g.city_max_wall_hp(&g.cities[&cid]);
            let city = g.cities.get_mut(&cid).unwrap();
            if city.encampment_hp <= 0 && !city.encampment_pillaged {
                city.encampment_hp = 100;
            }
            if city.encampment_wall_hp < 0 {
                city.encampment_wall_hp = max;
            }
        }
        for cid in g.cities.keys().copied().collect::<Vec<_>>() {
            g.restore_other_defending_districts(cid);
        }
        let unit_ids: Vec<u32> = g.units.keys().copied().collect();
        for uid in unit_ids {
            let max_attacks = g.unit_max_attacks(uid);
            let unit = g.units.get_mut(&uid).unwrap();
            // Missing legacy fields already deserialize through `one_attack`.
            // Preserve a real mid-turn zero so save/load cannot restore an
            // attack that the unit has already spent.
            unit.attacks_left = unit.attacks_left.clamp(0, max_attacks);
            if unit.religion.is_none() && g.rules.units[unit.kind].class == "religious" {
                unit.religion = g.players[unit.owner].religion.clone();
            }
        }
        let governor_ids: Vec<Name> = g.rules.governors.keys().cloned().collect();
        for player in g.players.iter_mut() {
            // Favor lived in the generic counter map in pre-trade saves.
            // Migrate it once into the typed balance used by Congress and
            // diplomatic trades without changing the save format version.
            // Only a save with no favor field qualifies: the engine still adds
            // every grant to `counters["diplomatic_favor"]`, so it is a
            // lifetime total, and treating a spent balance of exactly zero as
            // "never migrated" handed a seat back everything it had ever
            // earned (seen by the core-state probe, #5749).
            if player.diplomatic_favor.is_nan() {
                player.diplomatic_favor = player
                    .counters
                    .get("diplomatic_favor")
                    .copied()
                    .unwrap_or(0)
                    .max(0) as f64;
            }
            if player.governor_roster.is_empty() && !player.governors.is_empty() {
                for (governor, city) in governor_ids.iter().zip(player.governors.iter().copied()) {
                    player.governor_roster.insert(
                        governor.to_string(),
                        GovernorState {
                            city: Some(city),
                            assigned_turn: 0,
                            disabled_until: 0,
                            promotions: BTreeSet::new(),
                        },
                    );
                }
                player.governor_titles_spent = player.governor_roster.len();
            }
        }
        g.refresh_great_person_offers();
        if needs_visibility_backfill {
            // Legacy saves know which tiles were explored but predate
            // last-seen snapshots. Seed those once from the loaded world.
            g.backfill_visibility_memory();
            g.refresh_all_visibility();
        }
        g.repair_legacy_war_log();
        g
}

#[cfg(test)]
mod trial63 {
    use super::*;
    use crate::ai::{run_game_observed, AdvancedAi, Ai, BasicAi};
    use serde_json::{json, Value};
    struct Dice(u64);
    impl Dice {
        fn of(&mut self, n: usize) -> usize { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 11) as usize % n }
        fn one_in(&mut self, n: usize) -> bool { self.of(n) == 0 }
    }
    fn boards(seed: u64, minors: usize) -> Vec<Game> {
        let mut game = Game::new_with(GameOptions::new(3, 40, 26, seed, 120, minors));
        let mut ais: Vec<Box<dyn Ai + Send>> = game.players.iter().map(|p| -> Box<dyn Ai + Send> { if p.is_major() { let mut ai = AdvancedAi::new(); ai.enable_site_deployment(); Box::new(ai) } else { Box::new(BasicAi::new()) } }).collect();
        let mut out = Vec::new();
        run_game_observed(&mut game, &mut ais, |b| if [1, 40, 80, 118].contains(&b.turn) { out.push(b.clone()); });
        out
    }
    fn drop_key(v: &mut Value, k: &str) { v.as_object_mut().unwrap().remove(k); }
    /// As before wars had numbers of their own.
    fn strip_conflicts(v: &mut Value) {
        match v {
            Value::Object(m) => { if m.contains_key("conflict") { m.insert("conflict".into(), json!(0)); m.insert("participants".into(), json!([])); } m.values_mut().for_each(strip_conflicts); }
            Value::Array(a) => a.iter_mut().for_each(strip_conflicts),
            _ => {}
        }
    }
    fn age(v: &mut Value, d: &mut Dice) {
        if d.one_in(3) { drop_key(v, "visibility_memory_version"); }
        if d.one_in(3) { drop_key(v, "future_tree_layout"); }
        if d.one_in(3) { v["speed"] = json!(["standard", "online", "marathon", "quick", "bogus"][d.of(5)]); }
        if d.one_in(3) { v["game_speed"] = json!(["Standard", "Online", "Marathon", "standard", "online"][d.of(5)]); }
        if d.one_in(6) { drop_key(v, "wars"); }
        if d.one_in(6) { drop_key(v, "concluded_wars"); }
        if d.one_in(8) { let t = d.of(3); if let Some(tiles) = v["map"]["tiles"].as_array_mut() { if let Some(x) = tiles.get_mut(t) { if x["terrain"].is_string() { x["terrain"] = json!("unknown"); } } } }
        if d.one_in(8) { v["players"][0]["civ"] = json!(["Atlantis", "Sumeria", "Player 1"][d.of(3)]); }
        if d.one_in(6) { let other: Vec<_> = leader_roster::all().iter().map(|e| e.civ.clone()).filter(|c| !leader_roster::uses_civ6_mechanics(c)).collect(); assert!(!other.is_empty()); v["players"][0]["civ"] = json!(other[d.of(other.len())]); }
        for log in ["wars", "concluded_wars"] { if d.one_in(2) { strip_conflicts(&mut v[log]); } }
        let cids: Vec<Value> = v["cities"].as_array().unwrap().iter().map(|c| c["id"].clone()).collect();
        for c in v["cities"].as_array_mut().unwrap() {
            if d.one_in(3) { c["wall_hp"] = json!([-1, 0, 50][d.of(3)]); }
            if d.one_in(3) { drop_key(c, "wall_hp"); }
            if d.one_in(2) { c["encampment_hp"] = json!([-1, 0, 40][d.of(3)]); }
            if d.one_in(2) { c["encampment_wall_hp"] = json!([-1, 0, 40][d.of(3)]); }
            if d.one_in(3) { c["encampment_pillaged"] = json!(d.one_in(2)); }
            if d.one_in(3) { drop_key(c, "defending_districts"); }
            if d.one_in(3) { let at = c["pos"].clone(); if let Some(x) = c["districts"].as_object_mut() { x.insert(["encampment", "ikanda", "thanh", "oppidum"][d.of(4)].to_string(), at); } }
            if d.one_in(3) { if let Some(x) = c["buildings"].as_array_mut() { x.push(json!("walls")); } }
        }
        for u in v["units"].as_array_mut().unwrap() {
            if d.one_in(4) { drop_key(u, "attacks_left"); } else if d.one_in(3) { u["attacks_left"] = json!([-2, 0, 1, 7][d.of(4)]); }
            if d.one_in(6) { u["kind"] = json!("missionary"); }
            if d.one_in(3) { drop_key(u, "religion"); }
        }
        for p in v["players"].as_array_mut().unwrap() {
            if d.one_in(3) { drop_key(p, "diplomatic_favor"); } else if d.one_in(3) { p["diplomatic_favor"] = json!(0.0); }
            if d.one_in(2) { p["counters"]["diplomatic_favor"] = json!([-4, 0, 60][d.of(3)]); }
            if d.one_in(3) { p["religion"] = json!("Trial"); }
            if d.one_in(3) { drop_key(p, "governor_roster"); p["governors"] = json!(cids.iter().take(d.of(4)).collect::<Vec<_>>()); }
        }
    }
    fn seen(g: &Game) -> String {
        let at: Vec<_> = g.units.values().map(|u| (u.id, g.unit_ids_at(u.pos).to_vec())).collect();
        let towns: Vec<_> = g.cities.values().map(|c| (c.id, g.city_by_pos.get(&g.map.tiles, c.pos).is_some())).collect();
        let rules = (g.rules.civs.keys().collect::<Vec<_>>(), g.rules.terrains.keys().collect::<Vec<_>>(), g.rules.techs.iter().map(|(k, t)| (*k, t.requires.clone())).collect::<Vec<_>>());
        format!("{} | {} {:?} | {at:?} | {towns:?} | {rules:?}", serde_json::to_string(g).unwrap(), g.speed, g.game_speed)
    }
    #[test]
    fn old_and_new_loaders_agree() {
        std::panic::set_hook(Box::new(|_| {}));
        let (mut saves, mut unreadable, mut panics, mut bad) = (0, 0, 0, Vec::new());
        for (seed, minors) in [(20_261_225, 2), (77, 4), (4_242, 0)] {
            for board in boards(seed, minors) {
                let plain = serde_json::to_value(&board).unwrap();
                for k in 0..60u64 {
                    let mut d = Dice(seed ^ (board.turn as u64) << 20 ^ (k + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
                    let mut v = plain.clone();
                    if k > 0 { age(&mut v, &mut d); }
                    let Ok(ser) = serde_json::from_value::<GameSer>(v) else { unreadable += 1; continue };
                    let twin = ser.clone();
                    let load = |f: fn(GameSer) -> Game, s: GameSer| std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| seen(&f(s)))).ok();
                    let (a, b) = (load(old_load, ser), load(<Game as From<GameSer>>::from, twin));
                    saves += 1; panics += usize::from(a.is_none());
                    if a != b { bad.push((seed, board.turn, k, a.is_some(), b.is_some())); }
                }
            }
        }
        let _ = std::panic::take_hook();
        println!("TRIAL63 {saves} saves, {unreadable} unreadable, {panics} neither loads, {} differ {:?}", bad.len(), &bad[..bad.len().min(6)]);
        assert!(bad.is_empty() && saves > 300 && panics * 3 < saves);
    }
}
