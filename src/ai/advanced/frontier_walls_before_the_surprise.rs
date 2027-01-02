//! `frontier-walls-before-the-surprise`: the early warning that protects an
//! original capital also matters to an exposed non-capital city. A visible
//! non-recon land soldier within eight tiles, belonging to a peaceful met
//! major with twice our military power, arms that city's first Walls and
//! brings Masonry forward. A sighting lasts ten Online turns. Once invested,
//! the wall finishes even when the sighting expires. The original-capital
//! policy remains independent. In the live opening a town without local
//! troops can train a defender while waiting for Masonry, or a shooter
//! behind completed walls against a visible siege column.
//! Separately, the live capital-wall treatment can protect one high-output
//! science city in native Conquest/Score duels. In T9 Brazil t97, two
//! stronger mounted units approached Panamá while a Consulate had one
//! turn left. The next turn offered two-turn Walls, but the city started a
//! Builder and was lost on t102. Keep that exact local warning long enough
//! to finish the Consulate and use the next open queue.
//! Aksu in the Deity t9 duel at 2026-12-03T025757Z was not selected as a
//! science hub. An unfriendly Australia with over twice our power showed a
//! Cuirassier and a Ranger four and five tiles away at t107. Four-turn
//! Walls were legal while the city spent its production on a Theater. The
//! Walls only started after the war opened and Aksu fell before they stood.
//! A local column like this can now prepare one native frontier even when
//! it is not the seat's dominant science city.
//!
//! `frontier-walls-read-the-massing` drops the power ratio for a column in
//! plain sight. In the filmed game `rhai5-ffa-20261224T213307Z` an army of
//! Knights, Warriors, Archers, a Trebuchet and a Battering Ram stood four and
//! five tiles from Sparda from turn 92 to 122. Its owner had 1.3 to 1.7 times
//! our power until turn 120, so the warning above stayed silent; Sparda
//! started its Walls on turn 121 and fell on 123, the turn war came. Over 92
//! live Hot Seat seats, war from a rival with [`MASSING_SOLDIERS`] land
//! soldiers within [`MASSING_TILES`] tiles of a city took 5 of 12 cities with
//! no Walls inside 30 turns, and 5 of 60 with the first Walls. Three visible
//! soldiers of one peaceful rival now arm that city's Walls at any ratio, for
//! as long as a sighting lasts. Everything else about the claim is the same,
//! and nothing happens without `frontier-walls-before-the-surprise`.

use super::*;

const FRONTIER_WATCH_TILES: i32 = 8;
const FRONTIER_WATCH_STANDARD: u32 = 15;
const FRONTIER_WALLS_RATIO: f64 = 2.0;
const FRONTIER_SETTLER_FINISH_TURNS: f64 = 2.0;

/// Land soldiers of one rival, in view together, that make a column.
pub(super) const MASSING_SOLDIERS: u32 = 3;
/// How near a city a column counts.
pub(super) const MASSING_TILES: i32 = 6;

const SCIENCE_HUB_THREAT_TILES: i32 = 4;
const SCIENCE_HUB_WARNING_TURNS: u32 = 2;
const SCIENCE_HUB_MIN_SCIENCE: f64 = 12.0;
const SCIENCE_HUB_FAST_WALL_TURNS: f64 = 2.0;
const NATIVE_APPROACH_TILES: i32 = 6;
const NATIVE_APPROACH_MAX_WALL_TURNS: f64 = 4.0;
const NATIVE_APPROACH_CITY_MARGIN: f64 = 7.0;

impl AdvancedAi {
    fn native_frontier_wall_profile(&self, g: &Game, pid: usize) -> bool {
        let v = &g.victory_conditions;
        self.capital_walls_before_the_surprise
            && pid == crate::game::MIRRORED_SEAT
            && !g.host_observed.is_empty()
            && g.game_speed == crate::setup::GameSpeed::Online
            && v.domination
            && v.score
            && !(v.science || v.culture || v.religious || v.diplomatic)
            && crate::mirror::modeled_major_player_count(g) == 2
    }

    fn remember_native_frontier_wall_warning(&mut self, g: &Game, pid: usize) {
        if !self.native_frontier_wall_profile(g, pid) {
            self.native_frontier_wall_warning = None;
            return;
        }
        let cities = g.player_city_ids(pid);
        // Do not derive yields on the early turns or when every plausible
        // science city already has Walls.
        if !cities.iter().any(|cid| {
            Self::frontier_watch_city(g, pid, *cid)
                && g.city_has_district_family(&g.cities[cid], crate::name!("campus"))
                && g.observed_city_yield_adjustments.contains_key(cid)
        }) {
            self.native_frontier_wall_warning = None;
            return;
        }

        let mut total = 0.0;
        let mut largest = None::<(u32, f64)>;
        for cid in cities {
            let science = g.city_yields(cid).science.max(0.0);
            total += science;
            if largest
                .is_none_or(|(prior, best)| science > best || (science == best && cid < prior))
            {
                largest = Some((cid, science));
            }
        }
        let Some((cid, _)) = largest.filter(|(cid, science)| {
            *science >= SCIENCE_HUB_MIN_SCIENCE
                && *science * 3.0 >= total
                && Self::frontier_watch_city(g, pid, *cid)
                && g.city_has_district_family(&g.cities[cid], crate::name!("campus"))
                && g.observed_city_yield_adjustments.contains_key(cid)
        }) else {
            self.native_frontier_wall_warning = None;
            return;
        };
        let at = g.cities[&cid].pos;
        let eligible = |other| {
            Self::frontier_watch_suspect(g, pid, other)
                && g.peace_treaty_until(pid, other).is_none()
                && !self.four_faces_spares(g, pid, other)
        };
        if let Some(rival) = self
            .base
            .native_wall_frontage(g, pid, cid, SCIENCE_HUB_THREAT_TILES)
            .filter(|other| eligible(*other))
        {
            self.native_frontier_wall_warning = Some((at, rival, g.turn));
        } else {
            self.native_frontier_wall_warning =
                self.native_frontier_wall_warning
                    .filter(|(city, rival, seen)| {
                        *city == at
                            && eligible(*rival)
                            && *seen <= g.turn
                            && g.turn - *seen <= SCIENCE_HUB_WARNING_TURNS
                    });
        }
    }

    fn claim_native_frontier_hub_walls(&self, g: &mut Game, pid: usize) {
        let Some((at, rival, seen)) = self.native_frontier_wall_warning else {
            return;
        };
        if !self.native_frontier_wall_profile(g, pid)
            || !Self::frontier_watch_suspect(g, pid, rival)
            || g.peace_treaty_until(pid, rival).is_some()
            || seen > g.turn
            || g.turn - seen > SCIENCE_HUB_WARNING_TURNS
        {
            return;
        }
        let Some(cid) = g
            .city_at(at)
            .filter(|cid| Self::frontier_watch_city(g, pid, *cid))
        else {
            return;
        };
        let walls = Item::Building {
            building: crate::name!("walls"),
        };
        let Some(turns) = g
            .host_production_turns(cid, &walls)
            .filter(|t| *t > 0.0 && *t <= SCIENCE_HUB_FAST_WALL_TURNS)
        else {
            return;
        };
        if !g.can_produce(pid, cid, &walls) {
            return;
        }
        if let Some(head) = g.cities[&cid].queue.first() {
            if *head == walls {
                return;
            }
            let head_turns = g
                .host_production_turns(cid, head)
                .filter(|t| t.is_finite() && *t > 0.0)
                .unwrap_or_else(|| {
                    g.item_remaining_cost_for_city(pid, cid, head)
                        / g.city_yields(cid).production.max(0.1)
                });
            if head_turns <= 1.0
                || (matches!(head, Item::Unit { unit } if unit == "settler")
                    && head_turns <= FRONTIER_SETTLER_FINISH_TURNS)
            {
                return;
            }
        }
        if g.apply(
            pid,
            &Action::Produce {
                city: cid,
                item: walls,
            },
        )
        .is_ok()
        {
            think!(self.journal(), Military, Decision,
                "{} prepares walls for its science hub", g.cities[&cid].name;
                "native science-hub walls: {} showed a stronger land column on t{seen}; {turns:.1} host turns",
                g.players[rival].civ);
        }
    }

    /// A real, stronger column gets one quick wall without waiting for
    /// damage or turning every exposed city into a construction project.
    fn claim_native_approach_walls(&self, g: &mut Game, pid: usize) {
        if !self.native_frontier_wall_profile(g, pid) {
            return;
        }
        let ours = g.military_power(pid).max(1.0);
        let Some(rival) = g.players.iter().find_map(|other| {
            (Self::frontier_watch_suspect(g, pid, other.id)
                && g.peace_treaty_until(pid, other.id).is_none()
                && !self.four_faces_spares(g, pid, other.id)
                && matches!(
                    other
                        .observed_diplomatic_state
                        .get(&pid)
                        .map(String::as_str),
                    Some("UNFRIENDLY" | "DENOUNCED")
                )
                && g.military_power(other.id) >= FRONTIER_WALLS_RATIO * ours)
                .then_some(other.id)
        }) else {
            return;
        };
        let visible = g.player_vision_frame(pid);
        let column: Vec<_> = g
            .units
            .values()
            .filter_map(|unit| {
                let spec = &g.rules.units[unit.kind];
                (unit.owner == rival
                    && spec.class == "military"
                    && spec.domain.as_deref().is_none_or(|domain| domain == "land")
                    && !g.is_embarked(unit)
                    && (spec.is_melee_capable() || spec.has_ranged_attack())
                    && g.sees(&visible, unit.pos)
                    && g.unit_visible_to(unit.id, pid))
                .then_some((
                    unit.pos,
                    spec.strength.max(spec.ranged_strength),
                    spec.is_melee_capable() && spec.promotion_class != "recon",
                ))
            })
            .collect();
        if column.len() < 2 {
            return;
        }
        let walls = Item::Building {
            building: crate::name!("walls"),
        };
        let mut pick = None::<(i32, i32, u32, f64)>;
        for cid in g.player_city_ids(pid) {
            if !Self::frontier_watch_city(g, pid, cid) {
                continue;
            }
            let city = &g.cities[&cid];
            let defense = g.city_strength(cid);
            let mut count = 0;
            let mut nearest_taker = i32::MAX;
            for (pos, strength, taker) in &column {
                let distance = g.wdist(city.pos, *pos);
                if distance > NATIVE_APPROACH_TILES
                    || *strength < defense + NATIVE_APPROACH_CITY_MARGIN
                {
                    continue;
                }
                count += 1;
                if *taker {
                    nearest_taker = nearest_taker.min(distance);
                }
            }
            if count < 2 || nearest_taker == i32::MAX {
                continue;
            }
            // Repeated claims in the same planning turn must not add other
            // cities once a watched frontier is already building its wall.
            if city.queue.first() == Some(&walls) {
                return;
            }
            let Some(turns) = g
                .host_production_turns(cid, &walls)
                .filter(|t| *t > 0.0 && *t <= NATIVE_APPROACH_MAX_WALL_TURNS)
            else {
                continue;
            };
            if !g.can_produce(pid, cid, &walls) {
                continue;
            }
            if let Some(head) = city.queue.first() {
                let remaining = g.item_remaining_cost_for_city(pid, cid, head);
                let head_turns = g
                    .host_production_turns(cid, head)
                    .filter(|t| t.is_finite() && *t > 0.0)
                    .unwrap_or_else(|| remaining / g.city_yields(cid).production.max(0.1));
                if head_turns <= 1.0
                    || (matches!(head, Item::Unit { unit } if unit == "settler")
                        && head_turns <= FRONTIER_SETTLER_FINISH_TURNS)
                {
                    continue;
                }
            }
            let priority = (nearest_taker, -city.pop, cid);
            if pick.is_none_or(|(distance, pop, id, _)| priority < (distance, pop, id)) {
                pick = Some((priority.0, priority.1, cid, turns));
            }
        }
        if let Some((distance, _, cid, turns)) = pick {
            if g.apply(
                pid,
                &Action::Produce {
                    city: cid,
                    item: walls,
                },
            )
            .is_ok()
            {
                think!(self.journal(), Military, Decision,
                    "{} builds walls before the stronger column arrives", g.cities[&cid].name;
                    "native approach walls: {} has a visible column with a taker {distance} tiles away; {turns:.1} host turns for Walls", g.players[rival].civ);
            }
        }
    }

    pub(super) fn frontier_watch_city(g: &Game, pid: usize, cid: u32) -> bool {
        g.cities.get(&cid).is_some_and(|city| {
            city.owner == pid && !city.is_capital && g.city_max_wall_hp(city) <= 0
        })
    }

    fn frontier_watch_suspect(g: &Game, pid: usize, other: usize) -> bool {
        g.players.get(other).is_some_and(|player| {
            other != pid
                && player.alive
                && player.is_major()
                && g.has_met(pid, other)
                && !g.same_team(pid, other)
                && !g.is_at_war(pid, other)
                && !g.are_friends(pid, other)
                && g.alliance_with(pid, other).is_none()
        })
    }

    #[cfg(test)]
    pub(super) fn remember_frontier_watch_sightings(&mut self, g: &Game, pid: usize) {
        let mut visible = None;
        self.remember_frontier_watch_sightings_with_vision(g, pid, &mut visible);
    }

    pub(super) fn remember_frontier_watch_sightings_with_vision(
        &mut self,
        g: &Game,
        pid: usize,
        visible: &mut Option<std::sync::Arc<TileBits>>,
    ) {
        self.remember_native_frontier_wall_warning(g, pid);
        if !self.frontier_walls_before_the_surprise {
            return;
        }
        let window = g.standard_duration(FRONTIER_WATCH_STANDARD);
        self.frontier_watch_sightings.retain(|(cid, _), seen| {
            Self::frontier_watch_city(g, pid, *cid) && *seen <= g.turn && g.turn - *seen <= window
        });
        self.frontier_massings.retain(|(cid, _), seen| {
            Self::frontier_watch_city(g, pid, *cid) && *seen <= g.turn && g.turn - *seen <= window
        });
        let watched: Vec<(u32, Pos)> = g
            .cities
            .values()
            .filter(|city| city.owner == pid && Self::frontier_watch_city(g, pid, city.id))
            .map(|city| (city.id, city.pos))
            .collect();
        if watched.is_empty() {
            return;
        }
        let mut columns: BTreeMap<(u32, usize), u32> = BTreeMap::new();
        for unit in g.units.values() {
            if !Self::frontier_watch_suspect(g, pid, unit.owner)
                || !g.rules.units[unit.kind].is_land_soldier()
            {
                continue;
            }
            if !watched
                .iter()
                .any(|&(_, at)| g.wdist(at, unit.pos) <= FRONTIER_WATCH_TILES)
            {
                continue;
            }
            let visible_ref = visible.get_or_insert_with(|| g.player_vision_frame(pid));
            if !g.sees(visible_ref, unit.pos) || !g.unit_visible_to(unit.id, pid) {
                continue;
            }
            for &(cid, at) in &watched {
                let away = g.wdist(at, unit.pos);
                if away <= FRONTIER_WATCH_TILES {
                    self.frontier_watch_sightings
                        .insert((cid, unit.owner), g.turn);
                }
                if away <= MASSING_TILES {
                    *columns.entry((cid, unit.owner)).or_default() += 1;
                }
            }
        }
        if self.frontier_walls_read_the_massing || self.large_no_barbarians_planning_game(g) {
            for (key, soldiers) in columns {
                if soldiers >= MASSING_SOLDIERS {
                    self.frontier_massings.insert(key, g.turn);
                }
            }
        }
    }

    pub(super) fn frontier_walls_threat(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
    ) -> Option<(usize, f64)> {
        if !self.frontier_walls_before_the_surprise || !Self::frontier_watch_city(g, pid, cid) {
            return None;
        }
        let ours = g.military_power(pid).max(1.0);
        let window = g.standard_duration(FRONTIER_WATCH_STANDARD);
        self.frontier_watch_sightings
            .iter()
            .filter(|((city, rival), seen)| {
                *city == cid
                    && **seen <= g.turn
                    && g.turn - **seen <= window
                    && Self::frontier_watch_suspect(g, pid, *rival)
                    // `four-faces-bars-the-surprise`: see
                    // `advanced/four_faces_bars_the_surprise.rs`.
                    && !self.four_faces_spares(g, pid, *rival)
            })
            .map(|((_, rival), _)| (*rival, g.military_power(*rival) / ours))
            .filter(|(rival, ratio)| {
                *ratio >= FRONTIER_WALLS_RATIO
                    || self.frontier_massings.contains_key(&(cid, *rival))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))
    }

    pub(super) fn frontier_walls_research_threat(
        &self,
        g: &Game,
        pid: usize,
    ) -> Option<(u32, usize, f64)> {
        if !self.frontier_walls_before_the_surprise {
            return None;
        }
        g.player_city_ids(pid)
            .into_iter()
            .filter_map(|cid| {
                self.frontier_walls_threat(g, pid, cid)
                    .map(|(rival, ratio)| (cid, rival, ratio))
            })
            .max_by(|a, b| a.2.total_cmp(&b.2).then(b.0.cmp(&a.0)).then(b.1.cmp(&a.1)))
    }

    pub(super) fn frontier_walls_research_goal(&self, g: &Game, pid: usize) -> Option<Name> {
        if !self.frontier_walls_before_the_surprise
            || g.players[pid].techs.contains(&crate::name!("masonry"))
        {
            return None;
        }
        self.frontier_walls_research_threat(g, pid)
            .map(|_| crate::name!("masonry"))
    }

    /// Roxburgh had walls but no troops. Two Spanish Swordsmen and a
    /// Catapult were visible on turn 47. The Holy Site needed ten turns,
    /// an Archer five. The city fell on turn 54.
    fn frontier_siege_approach(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        rival: usize,
        resuming: bool,
    ) -> bool {
        if !self.opening_invasion_rival(g, pid, rival) {
            return false;
        }
        let at = g.cities[&cid].pos;
        let mut gun = false;
        let mut takers = 0;
        let mut close = false;
        for id in g.player_unit_ids(rival) {
            let u = &g.units[&id];
            let distance = g.wdist(at, u.pos);
            let spec = &g.rules.units[u.kind];
            if distance > FRONTIER_WATCH_TILES
                || u.hp <= 0
                || !spec.is_land_soldier()
                || g.is_embarked(u)
                || !g.host_observed.contains(&u.pos)
                || !g.unit_visible_to(id, pid)
            {
                continue;
            }
            if spec.siege && spec.has_ranged_attack() {
                gun = true;
            } else if spec.is_melee_capable() {
                takers += 1;
                close |= distance <= MASSING_TILES;
            }
        }
        // Once work has started, keep it while both capturers remain
        // visible, even when the siege unit falls back into fog.
        takers >= 2 && (resuming || (gun && close))
    }

    /// At Coba two Warriors were already at the gates on turn 29. A
    /// Warrior could finish in one turn, before Walls were offered. The
    /// city started a Settler instead and was lost on turn 35. Do not
    /// displace an available wall or take a defender from another city.
    fn cover_opening_frontier(&self, g: &mut Game, pid: usize, walls: &Item) {
        if pid != crate::game::MIRRORED_SEAT
            || !self.plays_planning_rules()
            || g.host_buildable.is_empty()
            || g.host_observed.is_empty()
            || !Self::early_archers_window_open(g, pid)
            || g.at_war_with_a_major(pid)
        {
            return;
        }
        // Walls buy time to redeploy an existing shooter. Only train
        // the first one here, and leave a paid Settler at another post.
        let has_shooter = g.units.values().any(|u| {
            u.owner == pid && u.hp > 0 && Self::early_archers_shooter(&g.rules.units[u.kind])
        });
        let settler = Item::Unit {
            unit: crate::name!("settler"),
        };
        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            let walled = g.city_max_wall_hp(city) > 0;
            if city.is_capital
                || city.original_owner != pid
                || !g.host_buildable.contains_key(&cid)
                // A prior claim can already have moved the paid Settler
                // off the queue. Check saved work as well as the head.
                || g.item_invested_production(cid, &settler) > 0.0
                || (walled && has_shooter)
                || (!walled
                    && (g.players[pid].techs.contains(&crate::name!("masonry"))
                        || g.can_produce(pid, cid, walls)))
                || Self::capital_garrison(g, pid, cid) != 0
            {
                continue;
            }
            if let Some(head) = city.queue.first() {
                let prophet = g.players[pid].religion.is_none()
                    && match head {
                        Item::District { district, .. } => {
                            g.district_family(*district) == "holy_site"
                        }
                        Item::Building { building } => *building == "shrine",
                        Item::Project { project } => *project == "holy_site_prayers",
                        _ => false,
                    };
                if prophet || Self::active_queue_is_defensive(g, head) {
                    continue;
                }
            }
            let limit = if walled { 5.0 } else { 2.0 };
            let best = g
                .producible_items(pid, cid)
                .iter()
                .filter_map(|item| {
                    let Item::Unit { unit } = item else {
                        return None;
                    };
                    let spec = &g.rules.units[unit];
                    if !spec.is_land_soldier()
                        || spec.siege
                        || (walled && !Self::early_archers_shooter(spec))
                    {
                        return None;
                    }
                    let turns = g.host_production_turns(cid, item)?;
                    (turns >= 1.0 && turns <= limit).then_some((
                        turns,
                        spec.strength.max(spec.ranged_attack_strength()),
                        *unit,
                    ))
                })
                .min_by(|a, b| {
                    a.0.total_cmp(&b.0)
                        .then(b.1.total_cmp(&a.1))
                        .then(a.2.as_str().cmp(b.2.as_str()))
                });
            let Some((turns, _, unit)) = best else {
                continue;
            };
            // Coba's idle queue can receive a two-turn Builder earlier
            // in this pass. Only displace a quick build if it has no
            // investment and a defender can arrive strictly sooner.
            if city.queue.first().is_some_and(|head| {
                g.host_production_turns(cid, head).is_some_and(|t| {
                    t > 0.0
                        && t <= FRONTIER_SETTLER_FINISH_TURNS
                        && (t <= turns || g.item_invested_production(cid, head) > 0.0)
                })
            }) {
                continue;
            }
            let item = Item::Unit { unit };
            let resuming = g.item_invested_production(cid, &item) > 0.0;
            let Some(rival) = g.players.iter().map(|p| p.id).find(|&other| {
                if walled {
                    self.frontier_siege_approach(g, pid, cid, other, resuming)
                } else {
                    self.opening_invasion_at(g, pid, cid, other)
                }
            }) else {
                continue;
            };
            if g.apply(pid, &Action::Produce { city: cid, item }).is_ok() {
                think!(self.journal(), Military, Decision,
                    "{} trains a local defender before war", g.cities[&cid].name;
                    "frontier-walls-before-the-surprise: {} in {turns:.0} turns against {} with no local garrison",
                    crate::reasoning::plain(unit.as_str()), g.players[rival].civ);
                return;
            }
        }
    }

    pub(super) fn claim_frontier_walls_before_the_surprise(&self, g: &mut Game, pid: usize) {
        self.claim_native_second_city_open_walls(g, pid);
        self.claim_native_frontier_hub_walls(g, pid);
        self.claim_native_approach_walls(g, pid);
        if !self.frontier_walls_before_the_surprise {
            return;
        }
        let walls = Item::Building {
            building: crate::name!("walls"),
        };
        self.cover_opening_frontier(g, pid, &walls);
        for cid in g.player_city_ids(pid) {
            if !Self::frontier_watch_city(g, pid, cid) || !g.can_produce(pid, cid, &walls) {
                continue;
            }
            let threat = self.frontier_walls_threat(g, pid, cid);
            if threat.is_none() && g.item_invested_production(cid, &walls) <= 0.0 {
                continue;
            }
            let head = g.cities[&cid].queue.first().cloned();
            if head.as_ref() == Some(&walls) {
                continue;
            }
            let production = g.city_yields(cid).production.max(0.1);
            if let Some(item) = &head {
                let remaining = g.item_remaining_cost_for_city(pid, cid, item);
                let quote = g
                    .host_production_turns(cid, item)
                    .filter(|turns| turns.is_finite() && *turns > 0.0);
                // Manaus showed one turn on a Builder with 23 of 33 production
                // banked at 5 per turn. A fresh proposal can also show one
                // turn, but it has no work to protect from the wall claim.
                let finishes = match quote {
                    Some(turns) if g.item_invested_production(cid, item) > 0.0 => turns <= 1.0,
                    _ => remaining <= production + f64::EPSILON,
                };
                if finishes
                    || (matches!(item, Item::Unit { unit } if unit == "settler")
                        && quote.unwrap_or(remaining / production) <= FRONTIER_SETTLER_FINISH_TURNS)
                {
                    continue;
                }
            }
            if g.apply(
                pid,
                &Action::Produce {
                    city: cid,
                    item: walls.clone(),
                },
            )
            .is_err()
            {
                continue;
            }
            let turns = g
                .host_production_turns(cid, &walls)
                .filter(|turns| turns.is_finite() && *turns > 0.0)
                .unwrap_or_else(|| {
                    g.item_remaining_cost_for_city(pid, cid, &walls)
                        / g.city_yields(cid).production.max(0.1)
                });
            let why = threat.map_or_else(
                || "the already invested wall finishes".to_string(),
                |(rival, ratio)| {
                    let civ = &g.players[rival].civ;
                    if ratio >= FRONTIER_WALLS_RATIO {
                        format!("{civ} fields {ratio:.1}x our power and a soldier was seen within {FRONTIER_WATCH_TILES} tiles")
                    } else {
                        format!("{civ} showed {MASSING_SOLDIERS} or more soldiers within {MASSING_TILES} tiles at {ratio:.1}x our power")
                    }
                },
            );
            think!(self.journal(), Military, Decision,
                "{} prepares its frontier walls", g.cities[&cid].name;
                "frontier-walls-before-the-surprise: {why}; {turns:.1} turns{}",
                head.map_or(String::new(), |item| format!(
                    "; {} keeps its progress", Self::plain_item(&item))));
        }
    }

    /// The first frontier can need longer walls than a mature industrial
    /// city can quote. Native Deity Chalkidiki was idle on t28 with a
    /// nine-turn wall and three stronger Swedes inside four tiles. Its
    /// Builder took the slot, and the only other Macedonian city fell on
    /// t39. Keep the paid Slinger and take the next empty queue back from
    /// the governor's uninvested Builder, after the capital has committed
    /// to its own walls.
    fn claim_native_second_city_open_walls(&self, g: &mut Game, pid: usize) {
        if !self.native_frontier_wall_profile(g, pid) || g.turn > 45 {
            return;
        }
        let ids = g.player_city_ids(pid);
        let [a, b] = ids.as_slice() else {
            return;
        };
        let (capital, frontier) = if g.cities[a].is_capital {
            (*a, *b)
        } else if g.cities[b].is_capital {
            (*b, *a)
        } else {
            return;
        };
        let wall = Item::Building {
            building: crate::name!("walls"),
        };
        // The main writer runs after the governor. It may see the Builder
        // the governor just picked for an idle city. Protect every other
        // head and any real or saved Builder production.
        let queue = &g.cities[&frontier].queue;
        let free_slot = match queue.as_slice() {
            [] => true,
            [head @ Item::Unit { unit }] if *unit == "builder" => {
                g.item_invested_production(frontier, head) == 0.0
            }
            _ => false,
        };
        if !Self::frontier_watch_city(g, pid, frontier)
            || !free_slot
            || !(g.city_max_wall_hp(&g.cities[&capital]) > 0
                || g.cities[&capital].queue.first() == Some(&wall))
        {
            return;
        }
        // The mature approach claim handles four or fewer turns. This is
        // the early opening where the quote is longer but still plausible.
        let Some(turns) = g
            .host_production_turns(frontier, &wall)
            .filter(|t| t.is_finite() && *t > 4.0 && *t <= 10.0)
        else {
            return;
        };
        if !g.can_produce(pid, frontier, &wall) {
            return;
        }
        let Some(ours) = g
            .observed_military_power
            .get(&pid)
            .copied()
            .filter(|p| p.is_finite() && *p > 0.0)
        else {
            return;
        };
        let Some(rival) = g.players.iter().find(|p| {
            Self::frontier_watch_suspect(g, pid, p.id)
                && g.peace_treaty_until(pid, p.id).is_none()
                && matches!(
                    p.observed_diplomatic_state.get(&pid).map(String::as_str),
                    Some("UNFRIENDLY" | "DENOUNCED")
                )
                && g.observed_military_power
                    .get(&p.id)
                    .is_some_and(|power| power.is_finite() && *power >= 2.5 * ours)
        }) else {
            return;
        };
        let at = g.cities[&frontier].pos;
        let defense = g.city_strength(frontier);
        let mut saw_taker = false;
        let mut close = 0;
        for unit in g.units.values().filter(|u| {
            u.owner == rival.id
                && u.hp >= 40
                && g.rules.units[u.kind].is_land_soldier()
                && !g.is_embarked(u)
                && g.host_observed.contains(&u.pos)
                && g.unit_visible_to(u.id, pid)
                && g.wdist_capped(at, u.pos, 4) <= 4
        }) {
            let spec = &g.rules.units[unit.kind];
            if spec.strength.max(spec.ranged_strength) >= defense + 7.0 {
                close += 1;
                saw_taker |= spec.is_melee_capable();
            }
        }
        if close < 2 || !saw_taker {
            return;
        }
        let name = rival.civ.clone();
        if g.apply(
            pid,
            &Action::Produce {
                city: frontier,
                item: wall,
            },
        )
        .is_ok()
        {
            think!(self.journal(), Military, Decision,
                "{} opens its first walls before a stronger column arrives", g.cities[&frontier].name;
                "native early frontier walls: {name} has {close} observed soldiers inside four tiles; {turns:.0} host turns, no paid queue displaced");
        }
    }
}

#[cfg(test)]
mod tests;
