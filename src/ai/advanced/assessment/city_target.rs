//! How many cities the plan wants, and whether there is ground for another.

use super::land::LandCount;
use super::*;

impl AdvancedAi {
    pub(super) fn settling(&self, g: &Game, pid: usize, field: &Field) -> Settling {
        let held = field.cities.len();
        let desired_cities = self.city_horizon(g, pid, field);
        // The shared production contract is a horizon, not a promise to make
        // an impossible Settler. It deliberately sits after every expansion
        // variant so a religious conversion race, a science phase, or an
        // experimental arm cannot silently return either verification or the
        // standard tournament to a six- or eight-city plan.
        let desired_cities = if self.shared_city_target {
            desired_cities
                .clamp(SHARED_CITY_TARGET_FLOOR, SHARED_CITY_TARGET_CEILING)
                .max(held)
        } else {
            desired_cities
        };
        // `expansion-scales-with-difficulty`: the 4-6 band is a King-level
        // reading, and each rung above Prince hands the rivals a percentage of
        // every yield and free Settlers. Raise the horizon by the rung, never
        // lower it. `city_target_meets_the_map`'s practical-site room still
        // cuts it back down below; the Science contract is raised to meet it
        // instead (see the cap), because a `min` applied after this line
        // would swallow the widening on the very lane the ladder plays. See
        // `advanced/expansion_scales_with_difficulty.rs`.
        let wide_city_target = self.expansion_wide_city_target(g);
        let desired_cities =
            wide_city_target.map_or(desired_cities, |wide| desired_cities.max(wide));
        // `good-land-lifts-the-city-target`: one more city, to at most twelve,
        // for each good seat the empire can hold while a city still repays.
        // Every cut below still applies. See
        // `advanced/good_land_lifts_the_city_target.rs`.
        let desired_cities = self.good_land_city_target(g, pid, desired_cities, &field.cities);
        let has_site = self.has_settle_site(g, pid, &field.cities);
        // `land_grab` is a useful generic deployment policy, but its sixteen
        // city horizon is incompatible with an explicit Science contract. A
        // Science seat still settles enough productive cities to scale its
        // Campuses, then stops treating open land as the main objective. Never
        // lower the target beneath an empire that already exceeded the cap.
        // `science-expansion-phase` is the standing counter-hypothesis: while
        // a founded city can still mature into the super-linear pop term the
        // contract is deferred — the widened land-grab ceiling above sets the
        // window's target — and the cap resumes when the window closes.
        let desired_cities = if field.science_targeted()
            && field.specialization_active
            && !self.science_expansion_open(g)
        {
            let cap = if self.shared_city_target {
                SHARED_SCIENCE_CITY_TARGET
            } else {
                SCIENCE_CITY_TARGET_CAP
            };
            // `expansion-scales-with-difficulty`: the rung's horizon is the
            // floor of this cap, or the gene is inert on a Science seat —
            // `SCIENCE_CITY_TARGET_CAP` (6) is below every rung target the
            // gene sets (7 at Prince). `None` with the gene off, so the cap
            // reads its shipped constant.
            let cap = wide_city_target.map_or(cap, |wide| cap.max(wide));
            // On large No-Barbarians boards (e.g. 10p Large Pangaea), adaptive
            // seats expand past 10 cities while handicapped rivals reach 14-18.
            // Raise the specialized Science cap floor to 13 on large
            // No-Barbarians planning boards while keeping Barbarian-active and
            // frozen boards unchanged.
            let cap = if self.large_no_barbarians_planning_game(g) {
                cap.max(13)
            } else {
                cap
            };
            desired_cities.min(cap).max(held)
        } else {
            desired_cities
        };
        // `rival-pace`: a calibrated rival chair settles to the live field's
        // curve, last so that no widening above can lift it back. See
        // `advanced/rival_pace.rs`.
        let desired_cities = match self.rival_city_pace {
            Some(extra) => rival_pace::capped(g, desired_cities, held, extra),
            None => desired_cities,
        };
        let desired_cities = match self.rival_city_cap {
            Some(cap) => desired_cities.min(cap).max(held),
            None => desired_cities,
        };
        // `gene_screen --seat-pace`: a measured seat settles to the live
        // seat's own curve. See `advanced/rival_pace.rs`.
        let desired_cities = if self.seat_city_pace {
            rival_pace::seat_capped(g, desired_cities, held)
        } else {
            desired_cities
        };
        // `no-city-limit`: count the free seats that pay and note the lifted
        // settlement target the Settler paths read. The plan keeps its own
        // number, so the strategy below leaves its expansion half when it
        // did before. See `advanced/no_city_limit.rs`.
        self.note_no_city_limit_target(g, pid, desired_cities, &field.cities);
        Settling {
            desired_cities,
            has_site,
        }
    }

    /// The cities the land and the clock allow, before any contract cuts or
    /// lifts the number.
    fn city_horizon(&self, g: &Game, pid: usize, field: &Field) -> usize {
        // ★★★ `wide_map_capacity` REPAIRED 2026-08-19 after the 4,000-pair
        // native screen priced it at −3.4 pp wins with +2.3 pp score share
        // (z −4.5 / +16.5, seeds 40000000..) and the anchors at +3.45 cities
        // with no wins: a bigger empire that does not convert. The mechanism
        // is not subtle — two thirds of native games end by RELIGIOUS
        // conversion, a religious victory is won by converting cities, and
        // every extra unconverted city this flag buys is another follower
        // for the rival's clock.
        // (Second cut, same day: the first gate stood the target down once a
        // third of our cities flew a foreign faith. Measured on 1,200
        // verification pairs (seeds 43000000..) that signal arrives ~t120,
        // AFTER the capacity is consumed — the paired cities delta did not
        // move (+2.68 → +2.78). The regime split of the 4,000 screened pairs
        // names the early fact instead: +9.0 pp in games that do NOT end by
        // conversion (and +19.2, z +18.5, in the domination,score screen)
        // against −7.5 pp in games that do. So: the wide target stands while
        // a religious victory is disabled, or until the first RIVAL religion
        // is founded (~t40–70, before the settling window closes); from that
        // moment the conversion race is live and the narrow target stands.
        // A war-lane game keeps the full +19 by construction.)
        let large_nobarb = self.large_no_barbarians_planning_game(g);
        let conversion_race_live = g.victory_conditions.religious
            && g.players.iter().any(|player| {
                player.id != pid && player.alive && player.is_major() && player.religion.is_some()
            });
        // On large No-Barbarians planning boards (e.g. 10p Large Pangaea),
        // rival religions are founded by turn 35 while games are decided by
        // Science/Culture scale against 14-18 city rivals. Keep the wide map
        // horizon open up to 14 cities instead of collapsing to 9->10.
        let wide_map = self.wide_map_capacity && (!conversion_race_live || large_nobarb);
        let board = LandCount::of(g);
        let map_capacity = if wide_map {
            // Live-bridge pricing: one city per 45 passable tiles, ceiling
            // twelve (fourteen on large No-Barbarians planning boards). A fresh
            // live mirror knows the world's dimensions but deliberately carries
            // only revealed terrain, so its counted passable land is smallest
            // precisely when expansion must begin. Treat fog as unknown
            // capacity, not proof of a three-city map. Practical-site checks
            // still stop production when sites run out.
            //
            // The floor answers the opening; the fogged MIDDLE game is what
            // `fog_land_capacity` answers, by reading the land share of what
            // is known across the whole board. See that flag.
            let land = if self.fog_land_capacity {
                board.through_the_fog(board.land)
            } else {
                board.land
            };
            let wide_cap = if large_nobarb { 14 } else { 12 };
            (2 + land / 45)
                .clamp(3, wide_cap)
                .max(PRODUCTION_CITY_TARGET_FLOOR)
        } else {
            (2 + board.land / 55).clamp(3, 9)
        };
        // Expansion must compound before it pays back. Add roughly one city
        // per era instead of continuously raising the target and starving a
        // young empire of districts, buildings, and population growth. Scale
        // the cadence with game speed; the old fixed turn-175 cutoff expired
        // before the five-city target even became active on Standard speed.
        // See `era_paced_expansion`: an era of the Settler game is forty
        // Online turns, not sixty.
        let city_cadence = g
            .standard_duration(if large_nobarb && wide_map {
                40
            } else if self.era_paced_expansion {
                60
            } else {
                90
            })
            .max(1) as usize;
        // Historical controls keep the old six-city planning ceiling. The
        // production delegation flag is also the compatibility boundary that
        // lets the promoted controller consume the full land-aware capacity.
        let city_ceiling = if self.plan_city_target {
            map_capacity
        } else {
            map_capacity.min(6)
        };
        // The deployed wide treatment formerly changed only the late ceiling,
        // leaving the current live opening bound at three cities. Start that
        // plan at the measured six-city floor; ordinary Advanced and the
        // frozen anchor retain three. On large No-Barbarians planning boards,
        // pair the 14-city ceiling with an 8-city base and 40-standard-turn
        // cadence so desired cities climbs past 10 from turn 60 Online (11 at
        // t60, 12 at t80, 13 at t100, 14 at t120) instead of remaining stuck at
        // 10 until turn 150.
        let city_floor = if wide_map {
            let floor = if large_nobarb {
                PRODUCTION_CITY_TARGET_FLOOR + 2
            } else {
                PRODUCTION_CITY_TARGET_FLOOR
            };
            self.city_target_floor.max(floor)
        } else {
            self.city_target_floor
        };
        // ★★★★ THE LAND GRAB WANTS THE LAND, NOT A RUNG. See `land_grab`: the
        // seat leads the count at t50 and loses it by t150 because the target
        // climbs one rung per era while the rivals settle to the ground. With
        // it on, the target is the fog-estimated capacity itself — priced
        // denser than the wide-map ceiling — from turn one; the pipeline,
        // the practical-site search and the payback deadline pace the count.
        let ordinary_city_target = (city_floor + g.turn as usize / city_cadence).min(city_ceiling);
        if self.rapid_city_expansion_2 {
            rapid_city_expansion::city_target(g, ordinary_city_target, city_ceiling)
        } else if self.land_grab {
            self.land_grab_city_target(g, &board, field.science_targeted())
        } else {
            ordinary_city_target
        }
    }

    /// The land grab's city target: the fog-estimated capacity at one city per
    /// [`LAND_GRAB_TILES_PER_CITY`] tiles, wider on the Science lane while its
    /// cities can still mature.
    fn land_grab_city_target(&self, g: &Game, board: &LandCount, science_targeted: bool) -> usize {
        let land = if self.fog_land_capacity {
            board.through_the_fog(board.land)
        } else {
            board.land
        };
        // The science lane widens while a founded city can still mature
        // into the super-linear pop term; see
        // `SCIENCE_EXPANSION_CITY_CEILING`. Every other lane, and the
        // science lane's second half, keep the shared ceiling.
        let ceiling = if science_targeted && self.science_expansion_open(g) {
            SCIENCE_EXPANSION_CITY_CEILING
        } else {
            LAND_GRAB_CITY_CEILING
        };
        (2 + land / LAND_GRAB_TILES_PER_CITY).clamp(LAND_GRAB_CITY_FLOOR, ceiling)
    }

    /// `science-expansion-phase`: whether a city founded now still matures.
    fn science_expansion_open(&self, g: &Game) -> bool {
        self.science_expansion_phase && g.turn < g.standard_duration(SCIENCE_EXPANSION_UNTIL_TURN)
    }

    /// Whether a Settler has somewhere to go from one of our cities, or from
    /// where it stands before the first.
    fn has_settle_site(&self, g: &Game, pid: usize, cities: &[u32]) -> bool {
        const REACH: i32 = 10;
        let mut origins: Vec<Pos> = cities.iter().map(|cid| g.cities[cid].pos).collect();
        if origins.is_empty() {
            origins.extend(
                g.player_unit_ids(pid)
                    .into_iter()
                    .filter(|uid| g.units[uid].kind == "settler")
                    .map(|uid| g.units[&uid].pos),
            );
        }
        let has_shipbuilding = g.players[pid].techs.contains(&crate::name!("shipbuilding"));
        if !has_shipbuilding && origins.len() <= 1 {
            return origins
                .iter()
                .any(|pos| self.settle_site_exists(g, pid, *pos, REACH));
        }
        let mut shared = SettlementScanShared::default();
        // What a site is worth does not depend on the city the Settler would leave. Late in a
        // game no site is left, and every city looks at the same ones to find that out.
        let mut scores = SettlementScores::default();
        let mut site_within = |from: Pos, reach: i32| {
            !self
                .settle_sites_scanning_shared(
                    g,
                    pid,
                    from,
                    reach,
                    None,
                    Some(&mut scores),
                    true,
                    false,
                    Some(&mut shared),
                )
                .is_empty()
        };
        origins.into_iter().any(|pos| {
            site_within(pos, REACH)
                || (has_shipbuilding && site_within(pos, g.map.width + g.map.height))
        })
    }
}
