//! The navy: which ships, where they can launch and chart, and the water
//! research behind them.
//!
//! Where a hull can go: `city_is_coastal`, `city_has_open_water`,
//! `naval_city_can_launch`, and `waterborne` and `empire_is_coastal`. Whether
//! the empire wants a sea scout: `recon_is_the_missing_arm`,
//! `naval_recon_major_war`, `naval_recon_yields_to_land_recon`. What a sea scout
//! could chart: `naval_recon_waterway` and `naval_recon_can_chart_from`, with
//! `unseen_water_remains` and `is_sea_frontier`. What to build and research:
//! `best_naval_unit`, `naval_counts`, `naval_ambitions`, `water_research_goal`.
//!
//! Moved verbatim out of the `impl BasicAi` blocks in `ai.rs` (2026-11-06).
//! Methods the rest of `ai` calls are `pub(super)`, the same reach a private
//! method of `ai` had; the code is otherwise unchanged.

use super::*;
use crate::small_list::SmallList;

impl BasicAi {
    pub(super) fn best_naval_unit(&self, g: &Game, pid: usize, cid: u32) -> Option<Name> {
        // Open water, not merely water. See `city_has_open_water`: this is the
        // enqueue path that was building the stranded lake fleet.
        let launchable = if self.open_water_navy {
            Self::city_has_open_water(g, cid)
        } else {
            Self::city_is_coastal(g, cid)
        };
        if !launchable {
            return None;
        }
        let (total, melee, ranged, raiders, carriers) = Self::naval_counts(g, pid);
        let has_aircraft = g.units.values().any(|unit| {
            unit.owner == pid && g.rules.units[unit.kind].domain.as_deref() == Some("air")
        });
        let pangaea = g.map_script == crate::setup::MapScript::Pangaea;
        let protect_coal_grid = self.open_water_navy
            && pangaea
            && g.player_city_ids(pid).into_iter().any(|city_id| {
                let city = &g.cities[&city_id];
                city.buildings.iter().any(|building| {
                    g.building_is_family(*building, crate::name!("factory"))
                        || g.building_is_family(*building, crate::name!("coal_power_plant"))
                }) || g.city_power_demand(city) > g.city_power_supply(city)
            });
        g.rules
            .units
            .iter()
            .filter(|(name, spec)| {
                spec.class == "military"
                    && spec.domain.as_deref() == Some("sea")
                    && !(self.open_water_navy
                        && spec.promotion_class == "naval_carrier"
                        && (!has_aircraft || carriers > 0 || pangaea))
                    && g.can_produce(pid, cid, &Item::Unit { unit: **name })
                    && !self.native_unwalled_port_defers_slow_hull(g, pid, cid, **name)
            })
            .map(|(name, spec)| {
                let power = spec.strength.max(spec.ranged_attack_strength());
                let role = match spec.promotion_class.as_str() {
                    // A navy without melee ships can bombard but never take a
                    // coastal city; preserve at least half the fleet for that
                    // capturing/screening role.
                    "naval_melee" => 42.0 * (melee <= ranged + raiders) as i32 as f64,
                    "naval_ranged" => 34.0 * (ranged < melee.max(1)) as i32 as f64,
                    "naval_raider" => 22.0 * (total >= 2 && raiders == 0) as i32 as f64,
                    "naval_carrier" => {
                        if has_aircraft && carriers == 0 {
                            30.0
                        } else {
                            -120.0
                        }
                    }
                    _ => 0.0,
                };
                // On Pangaea, avoid burning scarce power-plant Coal on an idle
                // coastal warship when a non-Coal hull is producible.
                let coal_grid_penalty = if protect_coal_grid
                    && spec.requires_resource == Some(crate::name!("coal"))
                    && spec.resource_maintenance > 0.0
                {
                    120.0
                } else {
                    0.0
                };
                (
                    power * 3.0 + role - spec.cost * 0.04 - coal_grid_penalty,
                    *name,
                )
            })
            .max_by(|a, b| a.0.partial_cmp(&b.0).unwrap().then_with(|| b.1.cmp(&a.1)))
            .map(|(_, name)| name)
    }

    /// A generic peacetime fleet slot need not consume an unwalled town for
    /// half an era. On native Deity against Mali, Gelonus's host quoted an
    /// Ironclad at 53 turns and its first walls at 11; Mali invaded 19 turns
    /// later while the hull was still training. The faster ports were not
    /// proven to share this waterway. This only defers the slow fresh start,
    /// leaving military and development choices to the ordinary queue picker.
    fn native_unwalled_port_defers_slow_hull(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        unit: Name,
    ) -> bool {
        let victories = &g.victory_conditions;
        if !self.open_water_navy
            || pid != crate::game::MIRRORED_SEAT
            || g.host_observed.is_empty()
            || g.game_speed != crate::setup::GameSpeed::Online
            || !victories.domination
            || !victories.score
            || victories.science
            || victories.culture
            || victories.religious
            || victories.diplomatic
            || crate::mirror::modeled_major_player_count(g) != 2
            || g.observed_city_max_wall_hp.get(&cid) != Some(&0)
            || !g.cities[&cid].queue.is_empty()
        {
            return false;
        }
        let hull = Item::Unit { unit };
        let walls = Item::Building {
            building: crate::name!("walls"),
        };
        if g.item_invested_production(cid, &hull) > 0.0
            || !g.can_produce(pid, cid, &walls)
            || !g
                .host_production_turns(cid, &hull)
                .is_some_and(|turns| turns.is_finite() && turns >= 25.0)
            || !g
                .host_production_turns(cid, &walls)
                .is_some_and(|turns| turns.is_finite() && turns > 0.0 && turns <= 12.0)
        {
            return false;
        }
        let Some(rival) = g
            .players
            .iter()
            .find(|p| p.id != pid && p.alive && p.is_major())
        else {
            return false;
        };
        if g.is_at_war(pid, rival.id)
            || !g.has_met(pid, rival.id)
            || !matches!(
                rival
                    .observed_diplomatic_state
                    .get(&pid)
                    .map(String::as_str),
                Some("UNFRIENDLY" | "DENOUNCED")
            )
        {
            return false;
        }
        let (Some(ours), Some(theirs)) = (
            g.observed_military_power.get(&pid),
            g.observed_military_power.get(&rival.id),
        ) else {
            return false;
        };
        if !ours.is_finite() || !theirs.is_finite() || *ours <= 0.0 || *theirs < *ours * 1.75 {
            return false;
        }
        // An already visible foreign ship makes a 25-plus-turn hull a
        // worse answer to the present warning, not a quicker one. Short
        // hulls and wartime needs have already been left alone above.
        // Preserve an amphibious expedition actually in progress nearby.
        !g.units.values().any(|u| {
            u.owner == pid
                && u.kind == "settler"
                && g.is_embarked(u)
                && g.wdist_capped(u.pos, g.cities[&cid].pos, HOME_THREAT_RADIUS)
                    <= HOME_THREAT_RADIUS
        })
    }

    /// Whether this empire has stopped being able to find anything.
    ///
    /// ★★★★★ THE SCOUTS DIE AND NOTHING REPLACES THEM, so the map stops being
    /// revealed and the game is played against whichever rivals happen to live
    /// next door. `pick_item` is handed counts of settlers, builders, traders,
    /// siege support, military, melee and ranged — recon is not among them, and
    /// `OPENING_MENU` is the only place a scout is ever named. Once the openers
    /// are gone the empire is permanently blind and nothing in the build order
    /// notices.
    ///
    /// Measured on live run `civvis-20260808T142724Z`, 251 turns:
    ///
    /// | turn | 25 | 75 | 100 | 150 | 200 | 250 |
    /// |------|----|----|-----|-----|-----|-----|
    /// | recon units | 1 | 2 | **0** | **0** | **0** | **0** |
    /// | majors met | 1 | 2 | 2 | 2 | 2 | 4 |
    /// | total units | 5 | 12 | 13 | 20 | 11 | 22 |
    ///
    /// Zero recon from turn ~100 to the end — 150 turns — while the army grew
    /// to 22. Not one of the run's logged production decisions is a scout. At
    /// the final tile export **2,631 of 3,404 plots (77%) had never been seen**.
    /// The cost is not map trivia: of five major rivals, two were met in the
    /// first 40 turns and the other three stayed invisible, so the eventual
    /// winner was first seen on **turn 215 already holding 927 points** against
    /// our ~540. For 86% of that game every strategic assessment — campaign
    /// target, runaway-rival pressure, victory-lane denial — ran against the
    /// two weakest civilizations on the board, and reported us in the lead.
    ///
    /// Built from the BOARD like [`BasicAi::siege_is_the_missing_arm`] above,
    /// and for the same reason: this lives in `BasicAi`, the strategic plan
    /// does not reach here, and both facts it needs are already present. The
    /// live bridge mirrors a full-size map and reveals into `explored` as a
    /// strict subset of it, so the unexplored test is as live against
    /// Civilization VI as it is in a native game.
    ///
    /// ⚠ Bounded by one eye before city two and two afterwards. A developed
    /// empire that has missed a majority of at least three city-states can add
    /// exactly one third eye, but only after both ordinary Scouts are live;
    /// this cannot turn the opening or a two-Scout rebuild into Scout spam.
    /// Every arm also releases once there is no land left to chart.
    fn city_state_sweep_needs_third_eye(
        g: &Game,
        pid: usize,
        city_count: usize,
        owned_recon: usize,
    ) -> bool {
        if city_count < RECON_CITY_STATE_SWEEP_CITY_FLOOR || owned_recon < RECON_ARM_MAX {
            return false;
        }
        let (met, unmet) = g
            .players
            .iter()
            .filter(|player| {
                player.alive && player.is_minor && !player.is_barbarian && !player.is_free_city
            })
            .fold((0usize, 0usize), |(met, unmet), player| {
                if g.has_met(pid, player.id) {
                    (met + 1, unmet)
                } else {
                    (met, unmet + 1)
                }
            });
        unmet >= RECON_CITY_STATE_SWEEP_UNMET_MIN && unmet > met
    }

    pub(super) fn recon_is_the_missing_arm(&self, g: &Game, pid: usize) -> bool {
        self.recon_arm_is_short(g, pid, None)
    }

    /// [`Self::recon_is_the_missing_arm`], asked on behalf of the city whose
    /// queue already holds the replacement: with `holding`, a recon unit
    /// queued there or in a later city is not yet an eye. One queue then
    /// reads "still short" for each eye the arm lacks, lowest city first, so
    /// the eye it holds is the one being rebuilt and no more are held than
    /// are missing. See `advanced/land_eye_keeps_its_queue.rs`.
    pub(super) fn recon_arm_is_short(&self, g: &Game, pid: usize, holding: Option<u32>) -> bool {
        if !self.recon_replacement || self.minor || self.barb {
            return false;
        }
        let owned_recon = g.units.by_owner_arc().get(pid).map_or(0, |ids| {
            ids.iter()
                .filter(|id| {
                    g.units.get(id).is_some_and(|unit| {
                        g.rules.units[unit.kind].promotion_class == "recon"
                            && Self::unit_doctrine(g, unit.id) == UnitDoctrine::Recon
                    })
                })
                .count()
        });
        // ★★★★ A SCOUT ALREADY ON THE WAY IS AN EYE. This counted only recon
        // units standing on the map, so on any turn the empire had none,
        // EVERY city that came to `pick_item` read "the empire has no eyes"
        // and answered it: run civvis-20260816T213447Z, t139, five cities
        // start Skirmishers; t140, all seven start Rangers, and seven Rangers
        // are built. One in a queue anywhere is the arm being rebuilt.
        let mut city_count = 0usize;
        let mut queued_recon = 0usize;
        for city in g.cities.values().filter(|city| city.owner == pid) {
            city_count += 1;
            if holding.is_none_or(|held| city.id < held)
                && city.queue.iter().any(|item| {
                    matches!(item, Item::Unit { unit }
                    if g.rules.units.get(unit.as_str()).is_some_and(|spec| {
                        spec.class == "military" && spec.promotion_class == "recon"
                    }))
                })
            {
                queued_recon += 1;
            }
        }
        // A one-city empire gets the original single opening Scout. Once it
        // has two cities, retain one spare explorer: the last live match had
        // eleven city-states but met only five after its only Scout spent the
        // closing turns retreating around a hostile coast. The city gate keeps
        // that redundancy from stealing the initial Settler/Builder cadence.
        let recon_arm_target =
            if Self::city_state_sweep_needs_third_eye(g, pid, city_count, owned_recon) {
                RECON_CITY_STATE_SWEEP_ARM_MAX
            } else if city_count >= RECON_SECOND_EYE_CITY_FLOOR {
                RECON_ARM_MAX
            } else {
                1
            };
        if owned_recon + queued_recon >= recon_arm_target {
            return false;
        }
        // Somewhere left to go. A land scout is what this buys, so ask about
        // ground it could actually walk to rather than the whole globe —
        // otherwise an empire that has charted its continent keeps building
        // scouts to stare at an ocean.
        let explored = &g.players[pid].explored;
        with_waterway_rules(&g.rules, |info| {
            let tiles = g.map.tiles.values().as_slice();
            for tile in tiles {
                let tf = info.terrain_flag(tile.terrain);
                if (tf & WATERWAY_FLAG_WATER) != 0 {
                    continue;
                }
                let passable = if (tf & WATERWAY_FLAG_UNKNOWN) != 0 {
                    tile.assumed_traversable
                } else {
                    (tf & WATERWAY_FLAG_PASSABLE) != 0
                };
                if !passable {
                    continue;
                }
                if tile.feature.is_some_and(|f| info.is_impassable_feature(f)) {
                    continue;
                }
                if !explored.contains(&tile.pos) {
                    return true;
                }
            }
            false
        })
    }

    /// Whether the sea arm needs its wartime redundancy. Keep this separate
    /// from the arm count so version 3 can yield an idle peacetime queue to a
    /// land scout without weakening the existing second-eye exception.
    pub(super) fn naval_recon_major_war(&self, g: &Game, pid: usize) -> bool {
        let by_owner = g.units.by_owner_arc();
        g.players.iter().any(|enemy| {
            enemy.id != pid
                && enemy.alive
                && enemy.is_major()
                && g.is_at_war(pid, enemy.id)
                && (by_owner.get(enemy.id).is_some_and(|ids| {
                    ids.iter().any(|id| {
                        g.units.get(id).is_some_and(|unit| {
                            g.map
                                .get(unit.pos)
                                .is_some_and(|tile| g.rules.is_water(tile))
                        })
                    })
                }) || (!enemy.is_barbarian
                    && g.cities
                        .values()
                        .any(|c| c.owner == enemy.id && Self::city_pos_is_coastal(g, c.pos))))
        })
    }

    /// V3's sea scout is an information complement, not a way to crowd out
    /// the scout that can reveal the empire's own continent. The basic
    /// picker already ranks `recon_pick` ahead of `naval_recon_pick`; the
    /// advanced idle-queue reserver uses this explicit gate to preserve that
    /// same ordering. A naval war remains a production exception because its
    /// second eye may be the only hull still free to chart.
    pub(crate) fn naval_recon_yields_to_land_recon(&self, g: &Game, pid: usize) -> bool {
        self.naval_recon_3
            && !self.naval_recon_major_war(g, pid)
            && self.recon_is_the_missing_arm(g, pid)
    }

    #[inline]
    pub(super) fn city_pos_is_coastal(g: &Game, pos: Pos) -> bool {
        g.plot_borders(pos, |tile| g.is_open_water(tile))
    }

    pub(crate) fn city_is_coastal(g: &Game, cid: u32) -> bool {
        g.cities
            .get(&cid)
            .is_some_and(|city| Self::city_pos_is_coastal(g, city.pos))
    }

    /// ★★★★★ WHETHER A HULL BUILT HERE HAS ANYWHERE TO SAIL.
    ///
    /// `city_is_coastal` asks only whether a ship may enter some adjacent tile, and a
    /// **lake is water**. Firaxis lets a lakeside city build a Galley and the
    /// Galley then spends the whole game on the lake — a real trap in the real
    /// game, faithfully reproduced, and the AI walked into it every time.
    ///
    /// Measured over three 150-turn six-player games: majors built 53 naval
    /// hulls, **20 of which never moved once**, 12 of those sitting on `lake`
    /// terrain. Only 17.2% of major naval unit-turns involved any movement,
    /// and a Galley was idle on 54.3% of its own turns — the largest single
    /// block of wasted major unit-turns in `audit`. Tracing the enqueue showed
    /// 12 of 15 naval builds in one game came from a city whose only adjacent
    /// water was lake.
    ///
    /// The stranded hull costs three times over: the production that built it,
    /// the gold maintenance it draws for the rest of the game, and — because
    /// it counts toward `desired_navy` — the fleet that could have sailed and
    /// now never gets ordered.
    ///
    /// Open water specifically, which is also Firaxis' own rule for a Harbour.
    /// Deliberately the six neighbours and not a flood fill: the exact
    /// question is the size of the connected body, and `production_value`
    /// cannot afford a flood fill per candidate per city per turn.
    pub(crate) fn city_has_open_water(g: &Game, cid: u32) -> bool {
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        if g.plot_borders(city.pos, |tile| g.is_open_sea(tile)) {
            return true;
        }
        // An inland city can launch through its completed Harbor.
        let harbor = crate::name!("harbor");
        city.districts.iter().any(|(district, pos)| {
            g.district_family(*district) == harbor
                && g.map.get(*pos).is_some_and(|tile| g.is_open_sea(tile))
        })
    }

    /// Use the same launch rule for the fleet budget and both production scorers.
    pub(crate) fn naval_city_can_launch(&self, g: &Game, cid: u32) -> bool {
        if self.open_water_navy {
            Self::city_has_open_water(g, cid)
        } else {
            Self::city_is_coastal(g, cid)
        }
    }

    /// Whether there is still water this empire has not seen — the sea's
    /// "somewhere left to go", read by the production arm and by the
    /// explorer roster alike.
    ///
    /// ★★★★★ ON THE LIVE SEAT THIS WAS FALSE FOR THE WHOLE GAME, EVERY GAME.
    /// The original test — a water tile outside `explored` — describes a
    /// native board, where the whole map exists and `explored` is the part
    /// of it the seat has looked at. The Civilization VI mirror has no such
    /// tile: it writes only revealed plots, `explored` IS the revealed set,
    /// and everything else is `unknown` terrain, which is not water. So the
    /// naval recon arm was dead on the seat it was built for — 25 live runs
    /// on 2026-08-18, zero sea-scout reservations, zero hulls in a 169-turn
    /// game with Cartography — while its tests, all on native boards, stayed
    /// green. Unseen water on a mirror is the fog at the edge of charted
    /// water: an `unknown` tile the mirror's frontier growth has marked
    /// `assumed_navigable`. Native boards never set that flag, so their
    /// answer is exactly the old one. See `mirror::grow_frontier`.
    pub(crate) fn unseen_water_remains(g: &Game, pid: usize) -> bool {
        let explored = &g.players[pid].explored;
        with_waterway_rules(&g.rules, |info| {
            let tiles = g.map.tiles.values().as_slice();
            for tile in tiles {
                let tf = info.terrain_flag(tile.terrain);
                if tile.assumed_navigable && (tf & WATERWAY_FLAG_UNKNOWN) != 0 {
                    return true;
                }
                if (tf & WATERWAY_FLAG_WATER) == 0 {
                    continue;
                }
                let passable = if (tf & WATERWAY_FLAG_UNKNOWN) != 0 {
                    tile.assumed_traversable
                } else {
                    (tf & WATERWAY_FLAG_PASSABLE) != 0
                };
                if !passable {
                    continue;
                }
                if tile.feature.is_some_and(|f| info.is_impassable_feature(f)) {
                    continue;
                }
                if !explored.contains(&tile.pos) {
                    return true;
                }
            }
            false
        })
    }

    /// Whether this civilization's naval units can cross Ocean tiles. This
    /// mirrors the sea portion of `Game::traversal_class`: a Galley penned
    /// behind deep water before Cartography has not found an open route.
    pub(super) fn naval_recon_can_cross_ocean(g: &Game, pid: usize) -> bool {
        (g.has_ability(pid, "mana") && !g.kupe_opens_on_land(pid))
            || g.tree_effect(pid, "ocean_navigation") > 0.0
            || (g.has_ability(pid, "knarr")
                && g.players[pid].techs.contains(&crate::name!("shipbuilding")))
            || g.erikson_opened_the_ocean(pid)
    }

    /// The navigable, known-water component reached from `starts`. Unknown
    /// terrain is deliberately not treated as water here: it may be a useful
    /// frontier to probe, but cannot turn a visible two-hex lake into an open
    /// sea by assumption.
    ///
    /// ⚠ **This is the reference definition, and production does not call it.**
    /// Nothing ever needed the component itself — both callers immediately
    /// reduced it to one boolean — while building it walked every tile of the
    /// ocean. `naval_recon_can_chart_from` decides the same boolean without
    /// materializing the set; this stays as the thing that check is tested
    /// against, so "they agree" is an assertion rather than a claim.
    #[cfg(test)]
    pub(super) fn naval_recon_waterway<I>(g: &Game, pid: usize, starts: I) -> BTreeSet<Pos>
    where
        I: IntoIterator<Item = Pos>,
    {
        let can_cross_ocean = Self::naval_recon_can_cross_ocean(g, pid);
        let navigable_water = |pos: Pos| {
            g.map.get(pos).is_some_and(|tile| {
                g.rules.is_passable(tile)
                    && g.rules.is_water(tile)
                    && (tile.terrain != "ocean" || can_cross_ocean)
            })
        };
        let mut waterway = BTreeSet::new();
        let mut frontier = VecDeque::new();
        for pos in starts {
            if navigable_water(pos) && waterway.insert(pos) {
                frontier.push_back(pos);
            }
        }
        while let Some(pos) = frontier.pop_front() {
            for neighbor in g.nbrs(pos) {
                if navigable_water(neighbor) && waterway.insert(neighbor) {
                    frontier.push_back(neighbor);
                }
            }
        }
        waterway
    }

    /// `naval_recon_waterway_can_chart` over the component reached from
    /// `starts`, decided while the walk runs and stopped the moment the answer
    /// is fixed.
    ///
    /// ★★★★★ THE COMPONENT WAS NEVER THE QUESTION, AND BUILDING IT WAS 13% OF
    /// THE SIMULATOR. The predicate is `size >= 4` — monotone — and two
    /// existential quantifiers over the same set. All three are settled by a
    /// prefix of the walk, so a coastal city on an unexplored sea is answered
    /// from about four tiles instead of the ocean's several thousand. The
    /// worst case is unchanged: a fully-charted body with no frontier still
    /// has to be exhausted to say "no".
    ///
    /// ⚠ The early exit is exact, not a heuristic, and this is the argument.
    /// Every tile counted here is a tile the reference set contains, so a
    /// `true` from a prefix is a `true` from the whole; and a walk that runs
    /// to exhaustion has dequeued exactly the reference set, so a `false` is
    /// the reference's `false`. `naval_recon_early_exit_agrees_with_the_full_walk`
    /// asserts the agreement over generated maps rather than trusting this
    /// paragraph. `city_has_open_water` above already records the rule this
    /// restores: "`production_value` cannot afford a flood fill per candidate
    /// per city per turn" — which is exactly what this arm was doing.
    pub(super) fn naval_recon_can_chart_from<I>(g: &Game, pid: usize, starts: I) -> bool
    where
        I: IntoIterator<Item = Pos>,
    {
        WaterwayCharts::new(g, pid).can_chart_from(g, starts)
    }

    /// `city_has_naval_recon_launch`, answered through one question's
    /// `WaterwayCharts`.
    pub(super) fn city_has_naval_recon_launch_charted(
        g: &Game,
        cid: u32,
        charts: &mut WaterwayCharts,
    ) -> bool {
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        charts.can_chart_from(g, g.nbrs(city.pos))
    }

    /// `naval_recon_ship_can_chart`, answered through one question's
    /// `WaterwayCharts`.
    pub(super) fn naval_recon_ship_can_chart_charted(
        g: &Game,
        uid: u32,
        charts: &mut WaterwayCharts,
    ) -> bool {
        let Some(unit) = g.units.get(&uid) else {
            return false;
        };
        let spec = &g.rules.units[unit.kind];
        if unit.owner != charts.pid
            || spec.class != "military"
            || spec.domain.as_deref() != Some("sea")
        {
            return false;
        }
        charts.can_chart_from(g, std::iter::once(unit.pos).chain(g.nbrs(unit.pos)))
    }

    /// A waterway pays for a dedicated scout only when it is genuinely roomy,
    /// reaches open water, and has either unseen water or a live-mirror
    /// frontier at its edge.
    ///
    /// ★★★★★ THE OPEN-WATER TEST IS THE ONE THAT WAS MISSING, AND IT COST MORE
    /// THAN THE SIZE TEST SAVED. `NAVAL_RECON_MIN_WATERWAY_TILES` is 4 — room
    /// for one full Galley move — so any lake of four tiles licensed a hull.
    /// A lake is a closed system: the scout charts all of it within a couple
    /// of turns, the frontier test then goes false, and the hull is stranded
    /// there for the rest of the game, drawing maintenance and counting
    /// against `desired_navy` so the fleet that could sail is never built.
    ///
    /// Measured over three 150-turn six-player games before the fix: majors
    /// built 53 naval hulls, **20 of which never moved once**, 12 of those
    /// sitting on `lake` terrain. Only 17.2% of major naval unit-turns
    /// involved any movement, and a Galley was idle on 54.3% of its own turns
    /// — the largest single block of wasted major unit-turns in `audit`.
    /// Tracing the enqueue showed 12 of 15 naval builds in one game came from
    /// a city whose only adjacent water was lake, all of them through this
    /// arm rather than through `production_value`, which is why the naval gate
    /// there never saw them.
    ///
    /// A size floor cannot express this: the question is not how much water
    /// there is, it is whether the water goes anywhere. Ocean tiles are
    /// already excluded from the flood fill until the civ can cross them, so
    /// a Galley's coastal waterway still qualifies on its `coast` tiles.
    #[cfg(test)]
    pub(super) fn naval_recon_waterway_can_chart(
        g: &Game,
        pid: usize,
        waterway: &BTreeSet<Pos>,
    ) -> bool {
        waterway.len() >= NAVAL_RECON_MIN_WATERWAY_TILES
            && waterway.iter().any(|pos| {
                g.map
                    .get(*pos)
                    .is_some_and(|tile| matches!(tile.terrain.as_str(), "coast" | "ocean"))
            })
            && waterway.iter().any(|pos| {
                !g.players[pid].explored.contains(pos)
                    || g.nbrs(*pos).into_iter().any(|neighbor| {
                        g.map
                            .get(neighbor)
                            .is_some_and(|tile| Self::is_sea_frontier(g, tile))
                    })
            })
    }

    /// An `unknown` tile a ship may plan toward: the mirror's frontier, in
    /// either of its priors. The land prior counts too, as it always has —
    /// the frontier makes no land/water claim — and the sea prior is the one
    /// a coast revealed to the horizon otherwise never gets.
    fn is_sea_frontier(g: &Game, tile: &crate::world::Tile) -> bool {
        g.rules.is_unknown(tile) && (g.rules.is_passable(tile) || tile.assumed_navigable)
    }

    /// Whether a city can launch a naval scout into water that can still
    /// reveal something useful. General coastal logic intentionally remains
    /// broad — a two-tile lake is coastal for yields and harbor rules — while
    /// reconnaissance needs an actual route.
    pub(super) fn city_has_naval_recon_launch(g: &Game, pid: usize, cid: u32) -> bool {
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        Self::naval_recon_can_chart_from(g, pid, g.nbrs(city.pos))
    }

    /// A ship stranded in a small lake is not the empire's naval eye. Keep
    /// this separate from a ship's combat availability: a linked escort or a
    /// hull with no fresh-water route must not suppress a real explorer.
    #[cfg(test)]
    pub(crate) fn naval_recon_ship_can_chart(g: &Game, pid: usize, uid: u32) -> bool {
        let Some(unit) = g.units.get(&uid) else {
            return false;
        };
        let spec = &g.rules.units[unit.kind];
        if unit.owner != pid || spec.class != "military" || spec.domain.as_deref() != Some("sea") {
            return false;
        }
        Self::naval_recon_can_chart_from(g, pid, std::iter::once(unit.pos).chain(g.nbrs(unit.pos)))
    }

    pub(crate) fn empire_is_coastal(g: &Game, pid: usize) -> bool {
        g.cities
            .values()
            .any(|c| c.owner == pid && Self::city_pos_is_coastal(g, c.pos))
    }

    /// Navigation is treated as a capability chain rather than an incidental
    /// unit unlock. Coastal empires first launch ships, then unlock general
    /// embarkation and harbors, and finally cross ocean once expansion has had
    /// time to reach the edge of its home landmass.
    /// Whether an empire has any use for the naval chain beyond Sailing:
    /// ships of its own, more than one coast to join up, room to settle
    /// overseas, or a war it may have to fight at sea.
    fn naval_ambitions(g: &Game, pid: usize) -> bool {
        let mut total_cities = 0usize;
        let mut coastal_cities = 0usize;
        for c in g.cities.values().filter(|c| c.owner == pid) {
            total_cities += 1;
            if Self::city_pos_is_coastal(g, c.pos) {
                coastal_cities += 1;
            }
        }
        if coastal_cities >= 2 {
            return true;
        }
        // A civilization still expanding may need to cross water to do it; a
        // single-city minor never does.
        if !g.players[pid].is_minor && total_cities >= 2 {
            return true;
        }
        let by_owner = g.units.by_owner_arc();
        let owns_ships = by_owner.get(pid).is_some_and(|ids| {
            ids.iter().any(|id| {
                g.units
                    .get(id)
                    .is_some_and(|unit| g.rules.units[unit.kind].domain.as_deref() == Some("sea"))
            })
        });
        if owns_ships {
            return true;
        }
        g.players.iter().any(|enemy| {
            enemy.id != pid
                && enemy.alive
                && !enemy.is_barbarian
                && g.is_at_war(pid, enemy.id)
                && (g
                    .cities
                    .values()
                    .any(|c| c.owner == enemy.id && Self::city_pos_is_coastal(g, c.pos))
                    || by_owner.get(enemy.id).is_some_and(|ids| {
                        ids.iter().any(|id| {
                            g.units.get(id).is_some_and(|unit| {
                                g.map
                                    .get(unit.pos)
                                    .is_some_and(|tile| g.rules.is_water(tile))
                            })
                        })
                    }))
        })
    }

    pub(crate) fn water_research_goal(g: &Game, pid: usize) -> Option<&'static str> {
        if !Self::empire_is_coastal(g, pid) {
            return None;
        }
        let player = &g.players[pid];
        if !player.techs.contains(&crate::name!("sailing")) {
            return Some("sailing");
        }
        // Past Sailing the naval chain gets expensive, and it overrides every
        // other research priority while it is being pursued. An empire with
        // nothing afloat and nowhere to sail spends those turns unable to
        // unlock the buildings that make its cities work - which left one-city
        // city-states grinding Shipbuilding for seventy turns on one
        // technology. Ask for a reason before committing to the rest.
        if !Self::naval_ambitions(g, pid) {
            return None;
        }
        if !player.techs.contains(&crate::name!("shipbuilding")) {
            return Some("shipbuilding");
        }
        let city_count = g.cities.values().filter(|c| c.owner == pid).count();
        if !player.techs.contains(&crate::name!("celestial_navigation"))
            && (g.turn >= 30 || city_count >= 2)
        {
            return Some("celestial_navigation");
        }
        if !player.techs.contains(&crate::name!("cartography")) {
            let ready = g.turn >= 55
                || city_count >= 3
                || g.units.by_owner_arc().get(pid).is_some_and(|ids| {
                    ids.iter()
                        .any(|id| g.units.get(id).is_some_and(|unit| unit.kind == "settler"))
                });
            if ready {
                let ocean = crate::name!("ocean");
                if g.map
                    .tiles
                    .values()
                    .as_slice()
                    .iter()
                    .any(|tile| tile.terrain == ocean)
                {
                    return Some("cartography");
                }
            }
            return None;
        }
        let by_owner = g.units.by_owner_arc();
        let naval_war = g.players.iter().any(|enemy| {
            enemy.id != pid
                && enemy.alive
                && g.is_at_war(pid, enemy.id)
                && (by_owner.get(enemy.id).is_some_and(|ids| {
                    ids.iter().any(|id| {
                        g.units.get(id).is_some_and(|unit| {
                            g.map
                                .get(unit.pos)
                                .is_some_and(|tile| g.rules.is_water(tile))
                        })
                    })
                }) || g
                    .cities
                    .values()
                    .any(|c| c.owner == enemy.id && Self::city_pos_is_coastal(g, c.pos)))
        });
        if naval_war {
            if !player.techs.contains(&crate::name!("square_rigging")) {
                return Some("square_rigging");
            }
            // After the first dedicated naval-ranged unlock, pursue later
            // fleet upgrades only when their era's prerequisite is already in
            // hand. This keeps naval readiness current without dragging an
            // ancient empire through an entire industrial branch at once.
            for (goal, prerequisite) in [
                ("steam_power", "industrialization"),
                ("refining", "rifling"),
                ("electricity", "steam_power"),
                ("combined_arms", "combustion"),
                ("lasers", "nuclear_fission"),
                ("telecommunications", "computers"),
            ] {
                if g.rules.techs.contains_key(goal)
                    && player.techs.contains(&Name::new(prerequisite))
                    && !player.techs.contains(&Name::new(goal))
                {
                    return Some(goal);
                }
            }
        }
        None
    }

    pub(crate) fn waterborne(g: &Game, uid: u32) -> bool {
        let unit = &g.units[&uid];
        g.rules.units[unit.kind].domain.as_deref() == Some("sea")
            || g.map
                .get(unit.pos)
                .is_some_and(|tile| g.rules.is_water(tile))
    }

    pub(crate) fn naval_counts(g: &Game, pid: usize) -> (usize, usize, usize, usize, usize) {
        let mut counts = (0, 0, 0, 0, 0);
        let mut add = |kind: Name| {
            let spec = &g.rules.units[kind];
            if spec.class != "military" || spec.domain.as_deref() != Some("sea") {
                return;
            }
            counts.0 += 1;
            match spec.promotion_class.as_str() {
                "naval_melee" => counts.1 += 1,
                "naval_ranged" => counts.2 += 1,
                "naval_raider" => counts.3 += 1,
                "naval_carrier" => counts.4 += 1,
                _ => {}
            }
        };
        if let Some(ids) = g.units.by_owner_arc().get(pid) {
            for id in ids {
                if let Some(unit) = g.units.get(id) {
                    add(unit.kind);
                }
            }
        }
        for city in g.cities.values().filter(|c| c.owner == pid) {
            if let Some(Item::Unit { unit }) = city.queue.first() {
                add(*unit);
            }
        }
        counts
    }
}

/// One question's memory of the seat's waterways: `naval_recon_can_chart_from`
/// for many start sets against one unchanging `&Game`.
///
/// ★★★ A CHARTED SEA WAS WALKED TO ITS LAST TILE ONCE PER CITY AND PER SHIP.
/// `naval_recon_is_the_missing_arm` asks every own hull, then every city twice
/// (the queued-eye count and the launch test), and late in a game the answer
/// is "no" — the slow case, which has to exhaust the whole body of water. A
/// coastal empire on one sea paid that flood a dozen-plus times per question.
///
/// ⚠ Exact, and this is the argument. The answer is a monotone predicate
/// (`size >= 4`, any open water, anything to chart) over the union of the
/// water components the starts touch. A component walked to its end is
/// remembered with its three totals, so another start inside it reads them
/// back instead of walking; distinct components add. A walk still stops the
/// moment the running union satisfies the predicate (a prefix of the union is
/// a subset of it), and such a partial walk is not remembered. The tables are
/// only valid for the `&Game` they were built against, so a `WaterwayCharts`
/// lives for one question and is dropped with it.
/// `naval_recon_early_exit_agrees_with_the_full_walk` asserts the agreement.
struct WaterwayCacheStamp {
    grid: crate::world::TileGridWeak,
    topology: crate::world::Topology,
    rules_weak: std::sync::Weak<crate::rules::Rules>,
    pid: usize,
    can_cross_ocean: bool,
    explored_state_id: u64,
    explored_len: usize,
}

struct WaterwayBuffers {
    /// Per map tile: generation tag for `component_of`.
    comp_gen: Vec<u32>,
    /// Per map tile: component id when `comp_gen[i] == active_gen`.
    component_of: Vec<u32>,
    /// Per map tile: walk generation tag that last queued it.
    queued_by: Vec<u32>,
    /// Reusable BFS buffers across walks.
    members: Vec<usize>,
    frontier: VecDeque<usize>,
    components: Vec<WaterwayTotals>,
    cached_stamp: Option<WaterwayCacheStamp>,
    cached_comp_gen: u32,
    next_comp_gen: u32,
    next_walk_gen: u32,
}

impl WaterwayBuffers {
    const fn new() -> Self {
        Self {
            comp_gen: Vec::new(),
            component_of: Vec::new(),
            queued_by: Vec::new(),
            members: Vec::new(),
            frontier: VecDeque::new(),
            components: Vec::new(),
            cached_stamp: None,
            cached_comp_gen: 0,
            next_comp_gen: 0,
            next_walk_gen: 0,
        }
    }
}

const WATERWAY_FLAG_WATER: u8 = 1 << 0;
const WATERWAY_FLAG_PASSABLE: u8 = 1 << 1;
const WATERWAY_FLAG_UNKNOWN: u8 = 1 << 2;

struct WaterwayRulesInfo {
    standard_water_terrains: bool,
    unknown_check: UnknownTerrainCheck,
    ocean: Name,
    coast: Name,
    lake: Name,
    terrain_flags: Vec<u8>,
    impassable_feature: Vec<bool>,
}

impl WaterwayRulesInfo {
    fn build(rules: &crate::rules::Rules) -> Self {
        let ocean = crate::name!("ocean");
        let coast = crate::name!("coast");
        let lake = crate::name!("lake");
        let mut unknown_check = UnknownTerrainCheck::None;
        let mut standard_water_terrains = true;
        let mut terrain_flags = Vec::new();
        for (&name, spec) in &rules.terrains {
            if spec.unknown {
                unknown_check = match unknown_check {
                    UnknownTerrainCheck::None => UnknownTerrainCheck::Single(name),
                    UnknownTerrainCheck::Single(_) | UnknownTerrainCheck::Multiple => {
                        UnknownTerrainCheck::Multiple
                    }
                };
            }
            let is_std = name == coast || name == ocean || name == lake;
            if is_std {
                if !spec.water || !spec.passable || spec.unknown {
                    standard_water_terrains = false;
                }
            } else if spec.water {
                standard_water_terrains = false;
            }
            let mut flags = 0u8;
            if spec.water {
                flags |= WATERWAY_FLAG_WATER;
            }
            if spec.passable {
                flags |= WATERWAY_FLAG_PASSABLE;
            }
            if spec.unknown {
                flags |= WATERWAY_FLAG_UNKNOWN;
            }
            let id = name.id() as usize;
            if id >= terrain_flags.len() {
                terrain_flags.resize(id + 1, 0);
            }
            terrain_flags[id] = flags;
        }
        let mut impassable_feature = Vec::new();
        for (&name, spec) in &rules.features {
            if spec.impassable {
                let id = name.id() as usize;
                if id >= impassable_feature.len() {
                    impassable_feature.resize(id + 1, false);
                }
                impassable_feature[id] = true;
            }
        }
        Self {
            standard_water_terrains,
            unknown_check,
            ocean,
            coast,
            lake,
            terrain_flags,
            impassable_feature,
        }
    }

    #[inline]
    fn terrain_flag(&self, terrain: Name) -> u8 {
        self.terrain_flags
            .get(terrain.id() as usize)
            .copied()
            .unwrap_or(0)
    }

    #[inline]
    fn is_impassable_feature(&self, feature: Name) -> bool {
        self.impassable_feature
            .get(feature.id() as usize)
            .copied()
            .unwrap_or(false)
    }
}

const WATERWAY_POOL_WAYS: usize = 4;

thread_local! {
    static WATERWAY_POOL: std::cell::RefCell<[Option<WaterwayBuffers>; WATERWAY_POOL_WAYS]> =
        const { std::cell::RefCell::new([const { None }; WATERWAY_POOL_WAYS]) };
}

#[inline]
fn with_waterway_rules<R>(
    rules: &crate::rules::Rules,
    f: impl FnOnce(&WaterwayRulesInfo) -> R,
) -> R {
    let info = rules
        .waterway_rules_info
        .get_or_init(|| WaterwayRulesInfo::build(rules));
    f(info)
}

#[derive(Clone, Copy)]
enum UnknownTerrainCheck {
    None,
    Single(Name),
    Multiple,
}

pub(super) struct WaterwayCharts {
    pid: usize,
    can_cross_ocean: bool,
    standard_water_terrains: bool,
    unknown_check: UnknownTerrainCheck,
    ocean: Name,
    coast: Name,
    lake: Name,
    /// Generation tag marking entries in `buf.component_of` that belong to this instance.
    active_comp_gen: u32,
    buf: Option<WaterwayBuffers>,
}

impl Drop for WaterwayCharts {
    fn drop(&mut self) {
        if let Some(buf) = self.buf.take() {
            WATERWAY_POOL.with(|cell| {
                if let Ok(mut slots) = cell.try_borrow_mut() {
                    let victim = slots
                        .iter()
                        .position(Option::is_none)
                        .unwrap_or(WATERWAY_POOL_WAYS - 1);
                    slots[..=victim].rotate_right(1);
                    slots[0] = Some(buf);
                }
            });
        }
    }
}

#[derive(Clone, Copy, Default)]
struct WaterwayTotals {
    tiles: usize,
    reaches_open_water: bool,
    charts_something: bool,
}

impl WaterwayTotals {
    fn with(self, other: WaterwayTotals) -> WaterwayTotals {
        WaterwayTotals {
            tiles: self.tiles + other.tiles,
            reaches_open_water: self.reaches_open_water || other.reaches_open_water,
            charts_something: self.charts_something || other.charts_something,
        }
    }

    fn can_chart(self) -> bool {
        self.tiles >= NAVAL_RECON_MIN_WATERWAY_TILES
            && self.reaches_open_water
            && self.charts_something
    }
}

impl WaterwayCharts {
    pub(super) fn new(g: &Game, pid: usize) -> Self {
        let (standard_water_terrains, unknown_check, ocean, coast, lake) =
            with_waterway_rules(&g.rules, |info| {
                (
                    info.standard_water_terrains,
                    info.unknown_check,
                    info.ocean,
                    info.coast,
                    info.lake,
                )
            });
        WaterwayCharts {
            pid,
            can_cross_ocean: BasicAi::naval_recon_can_cross_ocean(g, pid),
            standard_water_terrains,
            unknown_check,
            ocean,
            coast,
            lake,
            active_comp_gen: 0,
            buf: None,
        }
    }

    #[inline]
    fn navigable_tile(&self, info: &WaterwayRulesInfo, tile: &crate::world::Tile) -> bool {
        if self.standard_water_terrains {
            let t = tile.terrain;
            if !(t == self.coast || t == self.lake || (self.can_cross_ocean && t == self.ocean)) {
                return false;
            }
            tile.feature.is_none_or(|f| !info.is_impassable_feature(f))
        } else {
            if !self.can_cross_ocean && tile.terrain == self.ocean {
                return false;
            }
            let tf = info.terrain_flag(tile.terrain);
            (tf & WATERWAY_FLAG_WATER) != 0
                && (if (tf & WATERWAY_FLAG_UNKNOWN) != 0 {
                    tile.assumed_traversable
                } else {
                    (tf & WATERWAY_FLAG_PASSABLE) != 0
                })
                && tile.feature.is_none_or(|f| !info.is_impassable_feature(f))
        }
    }

    fn ensure_buffers(&mut self, g: &Game, tile_count: usize) {
        let exp = &g.players[self.pid].explored;
        let exp_state = exp.state_id();
        let exp_len = exp.len();
        let rules_ptr = std::sync::Arc::as_ptr(&g.rules);
        let matches_now = |s: &WaterwayCacheStamp| {
            s.pid == self.pid
                && s.can_cross_ocean == self.can_cross_ocean
                && s.explored_state_id == exp_state
                && s.explored_len == exp_len
                && s.topology == g.map.topology
                && s.grid.matches(&g.map.tiles)
                && s.rules_weak.strong_count() > 0
                && std::ptr::eq(s.rules_weak.as_ptr(), rules_ptr)
        };
        if let Some(buf) = self.buf.as_mut() {
            if !buf.cached_stamp.as_ref().is_some_and(matches_now) {
                buf.next_comp_gen = buf.next_comp_gen.wrapping_add(1);
                if buf.next_comp_gen == 0 {
                    buf.comp_gen.fill(0);
                    buf.next_comp_gen = 1;
                }
                buf.components.clear();
                buf.cached_comp_gen = buf.next_comp_gen;
                buf.cached_stamp = Some(WaterwayCacheStamp {
                    grid: g.map.tiles.weak_token(),
                    topology: g.map.topology,
                    rules_weak: std::sync::Arc::downgrade(&g.rules),
                    pid: self.pid,
                    can_cross_ocean: self.can_cross_ocean,
                    explored_state_id: exp_state,
                    explored_len: exp_len,
                });
                self.active_comp_gen = buf.cached_comp_gen;
            }
        } else {
            let (mut buf, hit) = WATERWAY_POOL.with(|cell| {
                if let Ok(mut slots) = cell.try_borrow_mut() {
                    if let Some(idx) = slots.iter().position(|slot| {
                        slot.as_ref()
                            .and_then(|b| b.cached_stamp.as_ref())
                            .is_some_and(matches_now)
                    }) {
                        return (slots[idx].take().unwrap(), true);
                    }
                    if let Some(buf) = slots.iter_mut().rev().find_map(Option::take) {
                        return (buf, false);
                    }
                }
                (WaterwayBuffers::new(), false)
            });
            if hit {
                self.active_comp_gen = buf.cached_comp_gen;
            } else {
                buf.next_comp_gen = buf.next_comp_gen.wrapping_add(1);
                if buf.next_comp_gen == 0 {
                    buf.comp_gen.fill(0);
                    buf.next_comp_gen = 1;
                }
                buf.components.clear();
                buf.cached_comp_gen = buf.next_comp_gen;
                buf.cached_stamp = Some(WaterwayCacheStamp {
                    grid: g.map.tiles.weak_token(),
                    topology: g.map.topology,
                    rules_weak: std::sync::Arc::downgrade(&g.rules),
                    pid: self.pid,
                    can_cross_ocean: self.can_cross_ocean,
                    explored_state_id: exp_state,
                    explored_len: exp_len,
                });
                self.active_comp_gen = buf.cached_comp_gen;
            }
            self.buf = Some(buf);
        }
        let buf = self.buf.as_mut().unwrap();
        if buf.comp_gen.len() < tile_count {
            buf.comp_gen.resize(tile_count, 0);
            buf.component_of.resize(tile_count, 0);
            buf.queued_by.resize(tile_count, 0);
        }
    }

    /// `BasicAi::naval_recon_can_chart_from(g, self.pid, starts)`.
    pub(super) fn can_chart_from<I>(&mut self, g: &Game, starts: I) -> bool
    where
        I: IntoIterator<Item = Pos>,
    {
        let grid_tiles = g.map.tiles.values().as_slice();
        self.ensure_buffers(g, grid_tiles.len());
        let comp_gen = self.active_comp_gen;
        let mut union = WaterwayTotals::default();
        let mut counted = SmallList::<u32, 8>::new(0);
        with_waterway_rules(&g.rules, |info| {
            for start in starts {
                let Some(index) = g.map.tiles.index_of(start) else {
                    continue;
                };
                if !self.navigable_tile(info, &grid_tiles[index]) {
                    continue;
                }
                let known = {
                    let buf = self.buf.as_ref().unwrap();
                    if buf.comp_gen[index] == comp_gen {
                        Some(buf.component_of[index])
                    } else {
                        None
                    }
                };
                let id = match known {
                    None => match self.walk(g, info, grid_tiles, index, union) {
                        Some(id) => id,
                        None => return true,
                    },
                    Some(known) => known,
                };
                if counted.push_new(id) {
                    let part = self.buf.as_ref().unwrap().components[id as usize];
                    union = union.with(part);
                    if union.can_chart() {
                        return true;
                    }
                }
            }
            union.can_chart()
        })
    }

    /// Walk the component holding `start`, which no remembered component
    /// holds. `None` when `before` plus a prefix of the walk already charts
    /// (the component is then not remembered); otherwise the new component's
    /// id.
    fn walk(
        &mut self,
        g: &Game,
        info: &WaterwayRulesInfo,
        grid_tiles: &[crate::world::Tile],
        start_index: usize,
        before: WaterwayTotals,
    ) -> Option<u32> {
        let comp_gen = self.active_comp_gen;
        let can_cross_ocean = self.can_cross_ocean;
        let standard_water_terrains = self.standard_water_terrains;
        let unknown_check = self.unknown_check;
        let ocean = self.ocean;
        let coast = self.coast;
        let lake = self.lake;
        let adj = g.map.cached_neighbor_indices();
        let explored = &g.players[self.pid].explored;
        let buf = self.buf.as_mut().unwrap();
        buf.next_walk_gen = buf.next_walk_gen.wrapping_add(1);
        if buf.next_walk_gen == 0 {
            buf.queued_by.fill(0);
            buf.next_walk_gen = 1;
        }
        let walk = buf.next_walk_gen;
        buf.members.clear();
        buf.frontier.clear();
        let mut totals = WaterwayTotals::default();
        buf.queued_by[start_index] = walk;
        buf.frontier.push_back(start_index);
        while let Some(index) = buf.frontier.pop_front() {
            let tile = &grid_tiles[index];
            buf.members.push(index);
            totals.tiles += 1;
            if !totals.reaches_open_water {
                totals.reaches_open_water = tile.terrain == coast || tile.terrain == ocean;
            }
            let fallback_nbrs;
            let nbrs = match adj {
                Some(a) => a[index].as_slice(),
                None => {
                    fallback_nbrs = g.map.neighbor_indices(index);
                    fallback_nbrs.as_slice()
                }
            };
            if !totals.charts_something {
                totals.charts_something = !explored.contains(&tile.pos)
                    || match unknown_check {
                        UnknownTerrainCheck::None => false,
                        UnknownTerrainCheck::Single(unknown) => nbrs.iter().any(|&nb| {
                            let nb_tile = &grid_tiles[nb as usize];
                            nb_tile.terrain == unknown
                                && (nb_tile.assumed_navigable
                                    || (nb_tile.assumed_traversable
                                        && nb_tile
                                            .feature
                                            .is_none_or(|f| !info.is_impassable_feature(f))))
                        }),
                        UnknownTerrainCheck::Multiple => nbrs
                            .iter()
                            .any(|&nb| BasicAi::is_sea_frontier(g, &grid_tiles[nb as usize])),
                    };
            }
            if before.with(totals).can_chart() {
                // ★★ REMEMBER A WATERWAY THAT CAN CHART ON ITS OWN. The walk
                // stops at the first tile that proves it, so nothing used to
                // be kept, and the next hull in the same ocean walked it all
                // again. Totals only grow as a walk widens, so the part seen
                // so far already licenses the whole component: mark what was
                // reached (visited and queued) as one chartable component.
                if totals.can_chart() {
                    let id = buf.components.len() as u32;
                    buf.components.push(totals);
                    for &member in &buf.members {
                        buf.comp_gen[member] = comp_gen;
                        buf.component_of[member] = id;
                    }
                    for &queued in &buf.frontier {
                        buf.comp_gen[queued] = comp_gen;
                        buf.component_of[queued] = id;
                    }
                }
                return None;
            }
            for &nb in nbrs {
                let next = nb as usize;
                if buf.queued_by[next] == walk {
                    continue;
                }
                let nb_tile = &grid_tiles[next];
                let navigable = if standard_water_terrains {
                    let t = nb_tile.terrain;
                    (t == coast || t == lake || (can_cross_ocean && t == ocean))
                        && nb_tile
                            .feature
                            .is_none_or(|f| !info.is_impassable_feature(f))
                } else {
                    (can_cross_ocean || nb_tile.terrain != ocean) && {
                        let tf = info.terrain_flag(nb_tile.terrain);
                        (tf & WATERWAY_FLAG_WATER) != 0
                            && (if (tf & WATERWAY_FLAG_UNKNOWN) != 0 {
                                nb_tile.assumed_traversable
                            } else {
                                (tf & WATERWAY_FLAG_PASSABLE) != 0
                            })
                            && nb_tile
                                .feature
                                .is_none_or(|f| !info.is_impassable_feature(f))
                    }
                };
                if !navigable {
                    continue;
                }
                // A finished component holds every navigable tile beside
                // it, so the only marked tile a fresh walk can reach is a
                // chartable part kept above: this water is that water.
                if buf.comp_gen[next] == comp_gen {
                    let known = buf.component_of[next];
                    if buf.components[known as usize].can_chart() {
                        for &member in &buf.members {
                            buf.comp_gen[member] = comp_gen;
                            buf.component_of[member] = known;
                        }
                        for &queued in &buf.frontier {
                            buf.comp_gen[queued] = comp_gen;
                            buf.component_of[queued] = known;
                        }
                        return None;
                    }
                }
                buf.queued_by[next] = walk;
                buf.frontier.push_back(next);
            }
        }
        let id = buf.components.len() as u32;
        buf.components.push(totals);
        for &member in &buf.members {
            buf.comp_gen[member] = comp_gen;
            buf.component_of[member] = id;
        }
        Some(id)
    }
}

#[cfg(test)]
mod tests;
