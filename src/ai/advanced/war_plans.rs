//! War plans: what a war can field and what it costs.
//!
//! The unit catalog and what the war can field (unlocks, staging routes,
//! remaining research, science and production per turn),
//! `remembered_rival_pressure`, `campaign_city_value`, and nuclear targets
//! and goals.
//!
//! Moved verbatim out of the one `impl AdvancedAi` block in `advanced.rs`
//! (2026-11-05). Methods the rest of the controller calls are `pub(super)`;
//! the code is otherwise unchanged.

use std::cell::RefCell;
use std::sync::{Arc, Weak};

use super::*;

struct CachedUnitCatalog {
    rules: Weak<crate::rules::Rules>,
    civ: String,
    uses_civ6_content: bool,
    allow_uniques: bool,
    withheld: Option<Name>,
    units: Arc<Vec<Name>>,
}

thread_local! {
    static UNIT_CATALOG_CACHE: RefCell<Vec<CachedUnitCatalog>> = const { RefCell::new(Vec::new()) };
}

impl AdvancedAi {
    fn cached_player_unit_catalog(g: &Game, pid: usize) -> Arc<Vec<Name>> {
        let civ_str = g.players[pid].civ.as_str();
        let uses_civ6_content = g.uses_civ6_content(pid);
        let allow_uniques = !(g.is_arena() && !g.tactics.unique_units);
        // Lincoln's America has no Rough Rider, nor Theodora's Byzantium a Tagma.
        let withheld = g.withheld_leader_unit(pid).map(|(_, unique)| unique);
        let rules_ptr = Arc::as_ptr(&g.rules);
        let hit = UNIT_CATALOG_CACHE.with(|cache| {
            let cache = cache.borrow();
            cache.iter().find_map(|entry| {
                (entry.civ == civ_str
                    && entry.uses_civ6_content == uses_civ6_content
                    && entry.allow_uniques == allow_uniques
                    && entry.withheld == withheld
                    && entry.rules.strong_count() > 0
                    && std::ptr::eq(entry.rules.as_ptr(), rules_ptr))
                .then(|| Arc::clone(&entry.units))
            })
        });
        if let Some(units) = hit {
            return units;
        }
        // `Game::player_unit_replacement` answers one unit by scanning the
        // whole roster, so asking it for every unit made the catalog
        // quadratic. One pass records, for each base unit, the first unique
        // this player owns that replaces it, in the same roster order that
        // function's `find` walks, under its same arena rule: every entry
        // resolves to the unit it would have named.
        let mut replacements: BTreeMap<Name, Name> = BTreeMap::new();
        if allow_uniques && uses_civ6_content {
            for (name, spec) in &g.rules.units {
                if let (Some(base), Some(owner)) = (spec.replaces, spec.unique_to.as_deref()) {
                    if owner == civ_str && withheld != Some(*name) {
                        replacements.entry(base).or_insert(*name);
                    }
                }
            }
        }
        let mut units = BTreeSet::new();
        for (name, spec) in &g.rules.units {
            if !spec.buildable
                || withheld == Some(*name)
                || spec
                    .unique_to
                    .as_deref()
                    .is_some_and(|owner| owner != civ_str)
            {
                continue;
            }
            let actual = replacements.get(name).copied().unwrap_or(*name);
            let actual_spec = &g.rules.units[actual];
            if actual_spec.buildable
                && actual_spec
                    .unique_to
                    .as_deref()
                    .is_none_or(|owner| owner == civ_str)
            {
                units.insert(actual);
            }
        }
        let units = Arc::new(units.into_iter().collect::<Vec<_>>());
        UNIT_CATALOG_CACHE.with(|cache| {
            let mut cache = cache.borrow_mut();
            cache.retain(|entry| entry.rules.strong_count() > 0);
            if cache.len() >= 128 {
                cache.remove(0);
            }
            cache.push(CachedUnitCatalog {
                rules: Arc::downgrade(&g.rules),
                civ: civ_str.to_owned(),
                uses_civ6_content,
                allow_uniques,
                withheld,
                units: Arc::clone(&units),
            });
        });
        units
    }

    /// Actual unit names available to this civilization, with generic units
    /// replaced by their uniques and foreign uniques removed.
    pub(super) fn player_unit_catalog(g: &Game, pid: usize) -> Vec<Name> {
        Self::cached_player_unit_catalog(g, pid).as_ref().clone()
    }

    pub(super) fn war_unit_unlocked(g: &Game, pid: usize, unit: Name) -> bool {
        let spec = &g.rules.units[unit];
        spec.tech
            .is_none_or(|tech| g.players[pid].techs.contains(&tech))
            && spec
                .civic
                .is_none_or(|civic| g.players[pid].civics.contains(&civic))
            && !g.unit_is_obsolete(pid, unit)
    }

    pub(super) fn war_staging_route(
        &self,
        g: &Game,
        pid: usize,
        target: usize,
        objective: Pos,
    ) -> Option<(u32, usize)> {
        let mut nearest: Option<(usize, u32)> = None;
        for uid in g.player_unit_ids(pid) {
            let spec = &g.rules.units[g.units[&uid].kind];
            if spec.class != "military"
                || !spec.is_melee_capable()
                || matches!(spec.domain.as_deref(), Some("sea" | "air"))
            {
                continue;
            }
            if let Some(steps) =
                self.war_staging_route_for_unit(g, pid, target, uid, objective, nearest)
            {
                nearest = Some(nearest.map_or((steps, uid), |held| held.min((steps, uid))));
            }
        }
        nearest.map(|(steps, uid)| (uid, steps))
    }

    /// The fewest steps `uid` marches to a staging tile of `objective`, as far as that can
    /// matter: `nearest` is the best march found so far, with its unit.
    ///
    /// A road has at least as many steps as its ends are tiles apart, so a goal no nearer than
    /// the best march is not routed to. A war of 2026-12 routed six units to 55 goals each, a
    /// seventh of what the Workshop planner spent on the turn. A trip through a mountain is one
    /// step however long it is, so a board with tunnels routes to every goal.
    fn war_staging_route_for_unit(
        &self,
        g: &Game,
        pid: usize,
        target: usize,
        uid: u32,
        objective: Pos,
        nearest: Option<(usize, u32)>,
    ) -> Option<usize> {
        let mut goals: Vec<Pos> = g
            .wdisk(
                objective,
                self.campaign_staging_reach(g, pid, target, objective),
            )
            .into_iter()
            .filter(|position| {
                self.campaign_staging_position(g, pid, target, uid, objective, *position)
            })
            .collect();
        goals.sort();
        let from = g.units[&uid].pos;
        let bounded = g.tunnels().is_none();
        let mut best = nearest;
        let mut shortest: Option<usize> = None;
        let mut passed_over: Vec<Pos> = Vec::new();
        for position in goals {
            let apart = g.wdist(from, position) as usize;
            if bounded && best.is_some_and(|held| (apart, uid) >= held) {
                passed_over.push(position);
                continue;
            }
            let Some(steps) = g.route_distance(uid, position, 0) else {
                continue;
            };
            if steps > 1 {
                passed_over.clear();
            }
            shortest = Some(shortest.map_or(steps, |held| held.min(steps)));
            best = Some(best.map_or((steps, uid), |held| held.min((steps, uid))));
        }
        // The router keeps the last road it found for a unit, and a later order to the same tile
        // follows it. Leave the one that routing to every goal left.
        for position in passed_over.into_iter().rev() {
            if g.route_distance(uid, position, 0)
                .is_some_and(|steps| steps > 1)
            {
                break;
            }
        }
        shortest
    }

    pub(super) fn war_remaining_research_cost(g: &Game, pid: usize, goal: Name) -> f64 {
        let mut path = g
            .rules
            .tech_ancestors
            .get(goal.as_str())
            .cloned()
            .unwrap_or_default();
        path.insert(goal.as_str().to_string());
        let mut cost: f64 = path
            .iter()
            .filter(|tech| !g.players[pid].techs.contains(&Name::new(tech)))
            .map(|tech| {
                g.host_remaining_research_cost(pid, Name::new(tech))
                    .unwrap_or_else(|| g.tech_cost(tech.as_str()))
            })
            .sum();
        if let Some(current) = g.players[pid].research.as_deref() {
            if path.contains(current)
                && g.host_remaining_research_cost(pid, Name::new(current))
                    .is_none()
            {
                cost -= g.players[pid].research_progress.min(g.tech_cost(current));
            }
        }
        cost.max(0.0)
    }

    pub(super) fn war_science_per_turn(g: &Game, pid: usize) -> f64 {
        let _memo = g.query_memo();
        g.player_city_ids(pid)
            .into_iter()
            .map(|city| g.city_yields(city).science)
            .sum::<f64>()
            .max(1.0)
    }

    pub(super) fn war_production_per_turn(g: &Game, pid: usize) -> f64 {
        let _memo = g.query_memo();
        g.player_city_ids(pid)
            .into_iter()
            .map(|city| g.city_yields(city).production)
            .sum::<f64>()
            .max(1.0)
    }

    /// The normal denial alarm starts at 78, which is right for an army that
    /// can move now but too late for a technology and two production projects.
    /// A Space Race gets the earlier warning because an Expedition is already
    /// an irreversible countdown; religious victories advance in coarse jumps
    /// and need the same lead time.
    fn nuclear_victory_threat(pressure: VictoryFocus) -> bool {
        match pressure.strategy {
            GrandStrategy::Science => pressure.progress >= 65,
            GrandStrategy::Religion => pressure.progress >= 67,
            GrandStrategy::Culture
            | GrandStrategy::Diplomacy
            | GrandStrategy::Conquest
            | GrandStrategy::Expansion => pressure.progress >= 78,
            GrandStrategy::Recovery => false,
        }
    }

    /// How much a functioning district matters to one particular victory.
    /// These are disruption values, not construction values: WMD damage
    /// pillages the district and every building attached to it, which makes a
    /// Spaceport running a launch much more valuable than a generic Campus.
    fn nuclear_victory_district_value(strategy: GrandStrategy, family: &str) -> f64 {
        let general = match family {
            "spaceport" => 320.0,
            "campus" => 150.0,
            "theater_square" | "holy_site" => 160.0,
            "diplomatic_quarter" => 140.0,
            "commercial_hub" | "harbor" => 100.0,
            "industrial_zone" | "encampment" => 90.0,
            "aerodrome" => 70.0,
            _ => 25.0,
        };
        general
            + match (strategy, family) {
                (GrandStrategy::Science, "spaceport") => 850.0,
                (GrandStrategy::Science, "campus") => 260.0,
                (GrandStrategy::Science, "industrial_zone") => 180.0,
                (GrandStrategy::Culture, "theater_square") => 760.0,
                (GrandStrategy::Culture, "commercial_hub" | "harbor") => 160.0,
                (GrandStrategy::Religion, "holy_site") => 820.0,
                (GrandStrategy::Diplomacy, "diplomatic_quarter") => 720.0,
                (GrandStrategy::Diplomacy, "commercial_hub" | "harbor") => 240.0,
                (GrandStrategy::Conquest, "encampment") => 440.0,
                _ => 0.0,
            }
    }

    /// [`Self::rival_victory_pressure`] for `owner`, read once per scan.
    ///
    /// A scan reads one board, so a rival's pressure cannot change between
    /// the blast tiles and target cities it scores; `pressures` keeps each
    /// owner's reading for the rest of the scan.
    pub(super) fn remembered_rival_pressure(
        &self,
        g: &Game,
        owner: usize,
        pressures: &mut Vec<(usize, VictoryFocus)>,
    ) -> VictoryFocus {
        if let Some((_, focus)) = pressures.iter().find(|(seen, _)| *seen == owner) {
            return *focus;
        }
        let focus = self.rival_victory_pressure(g, owner);
        pressures.push((owner, focus));
        focus
    }

    /// Value the exact disruption a blast can cause at a city centre.  WMD
    /// resolution destroys deployed forces, strips population and walls, and
    /// pillages each district/building in its disk.  Scoring those effects is
    /// what makes a threatened Spaceport, Holy Site, or Diplomatic Quarter
    /// beat a merely walled city when it is the rival's actual win engine.
    ///
    /// `pressures` carries the scan's [`Self::remembered_rival_pressure`]
    /// readings from target to target.
    pub(super) fn nuclear_target_value(
        &self,
        g: &Game,
        pid: usize,
        target: Pos,
        thermonuclear: bool,
        pressures: &mut Vec<(usize, VictoryFocus)>,
    ) -> Option<f64> {
        let target_city = g.city_at(target)?;
        let target_ref = g.cities.get(&target_city)?;
        if target_ref.owner == pid {
            return None;
        }
        let radius = g.rules.wmds[if thermonuclear {
            "thermonuclear_device"
        } else {
            "nuclear_device"
        }]
        .blast_radius;
        let blast = g.wdisk(target, radius);
        let garrison = blast
            .iter()
            .flat_map(|position| g.unit_ids_at(*position))
            .filter(|unit| g.is_at_war(pid, g.units[unit].owner))
            .count();
        let hardness = g.city_strength(target_city) + target_ref.wall_hp as f64 / 10.0;
        let mut strategic = 0.0;
        for position in &blast {
            let Some(tile) = g.map.get(*position) else {
                continue;
            };
            let Some(hit_city_id) = tile.owner_city else {
                continue;
            };
            let Some(hit_city) = g.cities.get(&hit_city_id) else {
                continue;
            };
            // A target that overlaps our own or a neutral city's assets is
            // never a legal shot.  The live strike pass performs the same
            // safety check for units and every owned tile; doing the
            // permanent-city half here prevents research from chasing a
            // strategic asset it could not actually disrupt.
            if hit_city.owner == pid
                || (hit_city.owner != target_ref.owner && !g.is_at_war(pid, hit_city.owner))
            {
                return None;
            }
            let pressure = if g
                .players
                .get(hit_city.owner)
                .is_some_and(|player| player.is_major())
            {
                self.remembered_rival_pressure(g, hit_city.owner, pressures)
            } else {
                VictoryFocus {
                    strategy: GrandStrategy::Expansion,
                    progress: 0,
                }
            };
            if g.city_at(*position) == Some(hit_city_id) {
                // A blast halves population, so dense and capital cities still
                // matter even when the opponent's victory asset is next door.
                strategic += hit_city.pop.max(1) as f64 * 3.0;
                if hit_city.is_capital {
                    strategic += if pressure.strategy == GrandStrategy::Conquest {
                        300.0
                    } else {
                        130.0
                    };
                }
            }
            let Some(district) = tile.district else {
                continue;
            };
            if tile.pillaged {
                continue;
            }
            let family = g.district_family(district);
            let urgency = 0.5 + f64::from(pressure.progress.clamp(0, 100)) / 100.0;
            strategic +=
                Self::nuclear_victory_district_value(pressure.strategy, family.as_str()) * urgency;
            // `damage_tile_area` also pillages every building that belongs to
            // this district.  Construction cost is a conservative proxy for
            // the repair delay; the victory-specific district bonus above is
            // deliberately the larger term.
            strategic += hit_city
                .buildings
                .iter()
                .filter(|building| !hit_city.pillaged_buildings.contains(*building))
                .filter_map(|building| g.rules.buildings.get(building.as_str()))
                .filter(|building| {
                    building
                        .district
                        .is_some_and(|required| g.district_family(required) == family)
                })
                .map(|building| building.cost * 0.18)
                .sum::<f64>();
            let queued_project = match hit_city.queue.first() {
                Some(Item::Project { project }) => match (pressure.strategy, family.as_str()) {
                    (GrandStrategy::Science, "spaceport")
                        if Game::is_space_race_project(project.as_str()) =>
                    {
                        700.0
                    }
                    (GrandStrategy::Religion, "holy_site") => 180.0,
                    (GrandStrategy::Culture, "theater_square") => 140.0,
                    (GrandStrategy::Diplomacy, "diplomatic_quarter") => 180.0,
                    _ => 0.0,
                },
                _ => 0.0,
            };
            strategic += queued_project * urgency;
        }
        // Preserve the old doctrine's hard-target floor, but let an exposed
        // win-condition asset clear it even when the city has not yet built
        // walls or a garrison.
        if hardness < 50.0 && garrison < 3 && strategic < 125.0 {
            return None;
        }
        Some(hardness + garrison as f64 * 12.0 + strategic)
    }

    /// Find a late-game nuclear response that can affect the board now.  A
    /// target must be revealed and inside the reach of a platform this seat
    /// holds today: this is a quick counter-program, not a hope that a future
    /// silo, bomber or submarine might eventually reach an unseen opponent.
    pub(super) fn nuclear_war_goal(
        &self,
        g: &Game,
        pid: usize,
        strategy: GrandStrategy,
        target_player: Option<usize>,
    ) -> Option<NuclearWarGoal> {
        // `nuclear-goal-needs-a-launcher`: see `advanced/nuclear_launcher.rs`.
        if self.nuclear_goal_has_no_launcher() {
            return None;
        }
        if !self.victory_planning
            || g.world_era < 4
            || !matches!(strategy, GrandStrategy::Conquest | GrandStrategy::Recovery)
        {
            return None;
        }
        // The nuclear projects run in the City Center. The production
        // menu checks each city's eligibility when choosing what to build.
        if g.player_city_ids(pid).is_empty() {
            return None;
        }
        let mut best: Option<(f64, NuclearWarGoal)> = None;
        let mut pressures = Vec::new();
        for rival in g.players.iter().filter(|rival| {
            rival.id != pid && rival.alive && rival.is_major() && !g.same_team(pid, rival.id)
        }) {
            let at_war = g.is_at_war(pid, rival.id);
            if strategy == GrandStrategy::Recovery && !at_war {
                continue;
            }
            let pressure = self.remembered_rival_pressure(g, rival.id, &mut pressures);
            let denial = Self::nuclear_victory_threat(pressure);
            let planned_target = self.plan.as_ref().is_some_and(|plan| {
                plan.strategy == GrandStrategy::Conquest && plan.target_player == Some(rival.id)
            });
            let committed = strategy == GrandStrategy::Conquest
                && (target_player == Some(rival.id)
                    || planned_target
                    || (target_player.is_none()
                        && self.victory_target == Some(VictoryTarget::Domination)));
            if !denial && !committed && !at_war {
                continue;
            }
            let target_values: Vec<(f64, bool)> = g
                .cities
                .values()
                .filter(|city| city.owner == rival.id)
                .filter(|city| g.players[pid].explored.contains(&city.pos))
                // Plan from the best device the program can unlock.  A
                // Spaceport two tiles from its centre is a real
                // thermonuclear target even if a standard device's smaller
                // blast cannot quite reach it; rejecting that board state
                // would strand the Fusion half of a useful counter-program.
                .filter_map(|city| {
                    let standard = g
                        .wmd_can_reach(pid, city.pos, false)
                        .then(|| self.nuclear_target_value(g, pid, city.pos, false, &mut pressures))
                        .flatten();
                    let thermonuclear = g
                        .wmd_can_reach(pid, city.pos, true)
                        .then(|| self.nuclear_target_value(g, pid, city.pos, true, &mut pressures))
                        .flatten();
                    let priority = standard
                        .into_iter()
                        .chain(thermonuclear)
                        .max_by(f64::total_cmp)?;
                    let needs_thermonuclear = thermonuclear.is_some_and(|value| {
                        standard.is_none_or(|ordinary| {
                            value >= ordinary + NUCLEAR_STRATEGIC_TARGET_FLOOR
                        })
                    });
                    Some((priority, needs_thermonuclear))
                })
                .collect();
            let Some((priority, needs_thermonuclear)) = target_values
                .iter()
                .copied()
                .max_by(|left, right| left.0.total_cmp(&right.0))
            else {
                continue;
            };
            let strategic_targets = target_values
                .iter()
                .filter(|(value, _)| *value >= NUCLEAR_STRATEGIC_TARGET_FLOOR)
                .count();
            let desired_stockpile = if pressure.progress >= 90 {
                NUCLEAR_ARSENAL_CAP
            } else if denial || strategic_targets >= 2 {
                2
            } else {
                1
            };
            let score = priority
                + f64::from(pressure.progress.max(0)) * 7.0
                + if committed { 190.0 } else { 0.0 }
                + if at_war { 55.0 } else { 0.0 };
            if best.as_ref().is_none_or(|(current, _)| score > *current) {
                best = Some((
                    score,
                    NuclearWarGoal {
                        pressure,
                        desired_stockpile,
                        priority,
                        needs_thermonuclear,
                    },
                ));
            }
        }
        best.map(|(_, goal)| goal)
    }

    /// Lower is a better operational objective. Unlike a nearest-city rule,
    /// this combines approach geometry, live defenses, staged forces,
    /// occupation pressure, development, and victory-denial value. It is the
    /// campaign analogue of a chess engine's move ordering: forces search the
    /// most forcing and profitable front first rather than the first legal one.
    pub(super) fn campaign_city_value(
        &self,
        g: &Game,
        pid: usize,
        city: &crate::game::City,
        strategy: GrandStrategy,
    ) -> f64 {
        // A campaign can remember a city it has seen, but cannot know that a
        // hidden city healed, lost its walls, or received a garrison this
        // turn.  Use the sighting refreshed at the start of the acting turn;
        // an unseen city with no report receives a conservative generic
        // defense estimate rather than its live private combat state.
        let sighting = self
            .battlefront_observation
            .then(|| self.remembered_city(city.id))
            .flatten();
        let conservative_unknown_city =
            self.battlefront_observation && self.blind_objective_strength;
        let observed_hp = sighting.map(|report| report.hp).unwrap_or_else(|| {
            if self.battlefront_observation {
                200
            } else {
                city.hp
            }
        });
        let observed_wall_hp = sighting.map(|report| report.wall_hp).unwrap_or_else(|| {
            if conservative_unknown_city {
                UNKNOWN_OBJECTIVE_WALL_HP
            } else if self.battlefront_observation {
                0
            } else {
                city.wall_hp
            }
        });
        let observed_strength = sighting.map(|report| report.strength).unwrap_or_else(|| {
            if conservative_unknown_city {
                UNKNOWN_OBJECTIVE_STRENGTH
            } else if self.battlefront_observation {
                20.0
            } else {
                g.city_strength(city.id)
            }
        });
        let observed_owner = sighting.map(|report| report.owner).unwrap_or(city.owner);
        let visible = self.battlefront_visibility(g, pid);
        let core_distance = g
            .player_city_ids(pid)
            .into_iter()
            .map(|mine| g.wdist(g.cities[&mine].pos, city.pos))
            .min()
            .unwrap_or(40);
        let military_units = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|unit| g.rules.units[g.units[unit].kind].class == "military")
            .collect::<Vec<_>>();
        let city_is_coastal = g.nbrs(city.pos).into_iter().any(|position| {
            g.map
                .get(position)
                .is_some_and(|tile| g.rules.is_water(tile))
        });
        let military_distance = military_units
            .iter()
            .filter(|unit| {
                let domain = g.rules.units[g.units[unit].kind].domain.as_deref();
                domain != Some("sea") || city_is_coastal
            })
            .map(|unit| g.wdist(g.units[unit].pos, city.pos))
            .min()
            .unwrap_or(core_distance);
        let has_land_force = military_units.iter().any(|unit| {
            !matches!(
                g.rules.units[g.units[unit].kind].domain.as_deref(),
                Some("sea" | "air")
            )
        });
        let has_naval_force = military_units
            .iter()
            .any(|unit| g.rules.units[g.units[unit].kind].domain.as_deref() == Some("sea"));
        // With no army yet, value prospective land staging rather than
        // declaring every objective sealed. Once forces exist, only count
        // adjacent tiles that the relevant land or naval arm can exploit.
        let plan_land_approach = has_land_force || !has_naval_force;
        let approaches = g
            .nbrs(city.pos)
            .into_iter()
            .filter(|position| {
                g.map.get(*position).is_some_and(|tile| {
                    g.rules.is_passable(tile)
                        && if g.rules.is_water(tile) {
                            has_naval_force
                        } else {
                            plan_land_approach
                        }
                })
            })
            .count();
        let friendly_local: f64 = g
            .units
            .values()
            .filter(|unit| unit.owner == pid && g.wdist(unit.pos, city.pos) <= 7)
            .filter(|unit| g.rules.units[unit.kind].class == "military")
            .map(|unit| crate::game::effective_strength(g.unit_strength(unit, true), unit.hp))
            .sum();
        let hostile_local: f64 = g
            .units
            .values()
            .filter(|unit| unit.owner == observed_owner && g.wdist(unit.pos, city.pos) <= 7)
            .filter(|unit| {
                !self.battlefront_observation
                    || (g.sees(&visible, unit.pos)
                        && self.battlefront_unit_visible(g, pid, unit.id))
            })
            .filter(|unit| g.rules.units[unit.kind].class == "military")
            .map(|unit| crate::game::effective_strength(g.unit_strength(unit, true), unit.hp))
            .sum::<f64>()
            + if self.battlefront_observation {
                self.belief.remembered_hidden_military_threat_in_view(
                    g,
                    pid,
                    &visible,
                    city.pos,
                    7,
                    BELIEF_PRESSURE_HORIZON,
                )
            } else {
                0.0
            };

        let friendly_pressure: f64 = g
            .cities
            .values()
            .filter(|source| source.owner == pid)
            .filter_map(|source| {
                let distance = g.wdist(source.pos, city.pos);
                (distance <= 9).then_some(source.pop.max(1) as f64 * (10 - distance) as f64)
            })
            .sum();
        let hostile_pressure: f64 = g
            .cities
            .values()
            .filter(|source| source.owner == city.owner && source.id != city.id)
            .filter_map(|source| {
                let distance = g.wdist(source.pos, city.pos);
                (distance <= 9).then_some(source.pop.max(1) as f64 * (10 - distance) as f64)
            })
            .sum();
        let occupation_risk = (hostile_pressure - friendly_pressure).max(0.0)
            * if strategy == GrandStrategy::Conquest {
                0.7
            } else {
                1.2
            };
        // An Original Capital cannot be razed, so taking it before the
        // surrounding population is controlled creates a forced keep/flip/
        // recapture cycle. Make the rest of that population the campaign
        // objective first; the cost disappears as soon as the capital can be
        // held, or when taking it would end the war or game outright.
        let unsupported_capture = if Self::should_defer_city_capture(g, pid, city.id) {
            10_000.0
        } else {
            0.0
        };

        let defenses = observed_strength * 1.8
            + observed_hp.max(0) as f64 * 0.12
            + observed_wall_hp.max(0) as f64 * 0.16;
        // The first city of a Domination campaign is a foothold, not just a
        // trophy. On the live King Brazil front we selected a 100-wall border
        // city over a nearby unwalled one; it upgraded to 400 walls during a
        // 25-turn assault that captured nothing. The generic defensive score
        // charges only 16 for those first 100 wall HP, less than two tiles of
        // march. Price the setup and bombardment time when ordering conquest
        // objectives; a lone walled city is still a valid target.
        let wall_breach_delay = if strategy == GrandStrategy::Conquest
            && self.active_victory_target(g) == Some(VictoryTarget::Domination)
            && observed_wall_hp > 0
        {
            55.0 + observed_wall_hp as f64 * 0.4
        } else {
            0.0
        };
        // See [`AdvancedAi::siege_commitment`]. `defenses` above already prefers
        // a weakened city, but only by ~37 points across the whole health bar —
        // less than the distance terms swing over five tiles. That is why the
        // campaign walks off a city at 25 hp with its walls down, and why Civ 6
        // then heals it back to full at 20 hp a turn. Price the health already
        // stripped from a *breached* city as the investment it is.
        //
        // `military_distance` is the reach test rather than `core_distance`
        // because the question is whether the army that broke this city can
        // still finish it, not whether the empire is nearby.
        let siege_commitment = if self.siege_commitment
            && observed_wall_hp <= 0
            && military_distance <= SIEGE_COMMITMENT_REACH
        {
            (CITY_MAX_HP - observed_hp).clamp(0, CITY_MAX_HP) as f64 * SIEGE_COMMITMENT_PER_HP
        } else {
            0.0
        };
        let local_balance = (hostile_local - friendly_local).clamp(-250.0, 250.0) * 0.45;
        let approach_cost = (6usize.saturating_sub(approaches)) as f64 * 11.0;
        let development = city.pop.max(1) as f64 * 7.0
            + city.buildings.len() as f64 * 5.0
            + city.districts.len() as f64 * 10.0
            + city.wonders.len() as f64 * 24.0;
        let capital_value = if city.is_capital {
            if strategy == GrandStrategy::Conquest {
                180.0
            } else {
                75.0
            }
        } else {
            0.0
        };
        let science_denial = if city.districts.contains_key(crate::name!("spaceport"))
            && self.rival_victory_pressure(g, city.owner).strategy == GrandStrategy::Science
        {
            110.0
        } else {
            0.0
        };
        let recapture_value = if city.original_owner == pid {
            135.0
        } else {
            0.0
        };
        let liberation_value = if city.original_owner != city.owner
            && city.original_owner != pid
            && g.players
                .get(city.original_owner)
                .is_some_and(|founder| !founder.is_barbarian)
            && strategy == GrandStrategy::Diplomacy
        {
            120.0
        } else {
            0.0
        };

        core_distance as f64 * 7.0
            + military_distance as f64 * 5.0
            + defenses
            + wall_breach_delay
            + local_balance
            + approach_cost
            + occupation_risk
            + unsupported_capture
            + self.conversion_hold_cost(g, pid, city.id)
            - development
            - capital_value
            - science_denial
            - recapture_value
            - liberation_value
            - siege_commitment
            - self.strategic_deposit_prey_value(g, pid, city, strategy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How the nearest march was found before the marches were bounded.
    fn routed_to_every_goal(
        ai: &AdvancedAi,
        g: &Game,
        pid: usize,
        target: usize,
        objective: Pos,
    ) -> Option<(u32, usize)> {
        g.player_unit_ids(pid)
            .into_iter()
            .filter_map(|uid| {
                let mut goals: Vec<Pos> = g
                    .wdisk(
                        objective,
                        ai.campaign_staging_reach(g, pid, target, objective),
                    )
                    .into_iter()
                    .filter(|position| {
                        ai.campaign_staging_position(g, pid, target, uid, objective, *position)
                    })
                    .collect();
                goals.sort();
                goals
                    .into_iter()
                    .filter_map(|position| g.route_distance(uid, position, 0))
                    .min()
                    .map(|steps| (uid, steps))
            })
            .min_by_key(|(uid, steps)| (*steps, *uid))
    }

    /// The same march, and the same road left behind for each unit, on boards
    /// with mountains and water, from units near the front and far from it.
    #[test]
    fn a_bounded_staging_march_is_the_one_every_goal_would_give() {
        let ai = AdvancedAi::new();
        let mut found = 0;
        let mut roads = 0;
        for seed in 0..8u64 {
            let mut game = Game::new_full(2, 40, 26, 91_200 + seed, 120, 0, false);
            let settler = game
                .player_unit_ids(1)
                .into_iter()
                .find(|uid| game.units[uid].kind == "settler")
                .expect("a rival begins with a settler");
            game.current = 1;
            game.apply(1, &Action::FoundCity { unit: settler })
                .expect("a start is a city site");
            game.current = 0;
            for uid in game.units.keys().copied().collect::<Vec<_>>() {
                game.remove_unit(uid);
            }
            game.record_contact(0, 1);
            let objective = game.cities[&game.player_city_ids(1)[0]].pos;
            let mut ground: Vec<Pos> = game
                .map
                .tiles
                .values()
                .filter(|tile| {
                    let apart = game.wdist(tile.pos, objective);
                    (2..=16).contains(&apart)
                        && game.rules.is_passable(tile)
                        && !game.rules.is_water(tile)
                })
                .map(|tile| tile.pos)
                .collect();
            // The farthest first, so that a later unit can have the nearer march.
            ground.sort_by_key(|pos| (std::cmp::Reverse(game.wdist(*pos, objective)), *pos));
            let apart = (ground.len() / 9).max(1);
            for at in ground.into_iter().step_by(apart) {
                game.spawn_test_unit("swordsman", 0, at);
            }
            let before = game.clone();
            let march = ai.war_staging_route(&game, 0, 1, objective);
            assert_eq!(
                march,
                routed_to_every_goal(&ai, &before, 0, 1, objective),
                "seed {seed}"
            );
            found += usize::from(march.is_some());
            for uid in game.player_unit_ids(0) {
                let road = game.kept_road(uid);
                assert_eq!(road, before.kept_road(uid), "seed {seed}, unit {uid}");
                roads += usize::from(road.is_some());
            }
        }
        assert!(found >= 4, "only {found} boards had a march to compare");
        assert!(roads >= 12, "only {roads} units had a road to compare");
    }
}
