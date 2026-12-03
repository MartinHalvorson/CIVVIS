//! The planning board contains observations, never authoritative hidden state.
//! Keep this inside Game so derived indexes can be rebuilt after redaction.
use super::*;

impl Game {
    /// `rules` plus the synthetic unknown terrain the decision view needs.
    /// Every seat builds a view every turn, and adding that one terrain to a
    /// private copy deep-cloned the whole ruleset each time. A replaced
    /// ruleset is a different `Arc`, and the reference held here makes
    /// `Arc::make_mut` copy the source rather than edit it in place, so a
    /// changed ruleset can never be served from this cell.
    fn rules_with_unknown_terrain(&self) -> Arc<Rules> {
        let mut cached = self.view_rules.borrow_mut();
        if let Some((source, derived)) = cached.as_ref() {
            if Arc::ptr_eq(source, &self.rules) {
                return Arc::clone(derived);
            }
        }
        let mut derived = (*self.rules).clone();
        derived.enable_unknown_terrain();
        let derived = Arc::new(derived);
        *cached = Some((Arc::clone(&self.rules), Arc::clone(&derived)));
        derived
    }

    /// A disposable decision board. Hidden terrain uses the same explicit
    /// unknown/prior representation as the Civilization VI mirror. Last-seen
    /// cities and terrain come from the observer's memory, not today's world.
    pub fn player_decision_view(&self, pid: usize) -> Self {
        // The authoritative board is only read here. Its loyalty and yield
        // readbacks below ask every owned and met city for its yields, each of
        // which values the owner's whole luxury allocation; one memo shares it.
        let _memo = self.query_memo();
        let visible = self.player_visibility(pid);
        let viewers = self.visibility_viewers(pid);
        // What each hex was last seen as across every viewer's memory: the
        // newest sighting, a later viewer winning a tie. With one viewer —
        // every seat with no team-mate or sharing ally — that is the seat's
        // own memory, read in place; with several, references into theirs.
        // It used to be a fresh map of copies of every remembered tile, built
        // for each of the 2,000-odd views a gene-screen game builds, though
        // the view copies only the tiles it does not see.
        let merged: Option<BTreeMap<Pos, (u32, &RememberedTile)>> =
            (viewers.len() > 1).then(|| {
                let mut tiles = BTreeMap::new();
                for &viewer in &viewers {
                    let memory = &self.players[viewer].remembered_tiles;
                    for (pos, tile) in memory.iter() {
                        let stamp = memory.seen_turn(pos);
                        if tiles.get(pos).is_none_or(|(old, _)| stamp >= *old) {
                            tiles.insert(*pos, (stamp, tile));
                        }
                    }
                }
                tiles
            });
        let known = |pos: &Pos| -> Option<&RememberedTile> {
            match &merged {
                Some(tiles) => tiles.get(pos).map(|(_, tile)| *tile),
                None => self.players[pid].remembered_tiles.get(pos),
            }
        };
        let mut remembered = BTreeMap::new();
        for &viewer in &viewers {
            for (id, city) in &self.players[viewer].remembered_cities {
                if remembered
                    .get(id)
                    .is_none_or(|old: &RememberedCity| city.seen_turn >= old.seen_turn)
                {
                    remembered.insert(*id, city.clone());
                }
            }
        }
        for city in self.cities.values().filter(|c| visible.contains(&c.pos)) {
            remembered.insert(city.id, self.remember_city_for_viewer(city, pid, &visible));
        }
        // A fort can be seen while its center stays under fog.
        for memory in remembered.values_mut() {
            self.refresh_defending_district_memory(memory, &visible);
        }
        remembered
            .retain(|id, city| !visible.contains(&city.pos) || self.city_at(city.pos) == Some(*id));
        let mut view = self.clone();
        view.observed_settlement_loyalty = self
            .observed_settlement_loyalty
            .as_ref()
            .filter(|reading| reading.player == pid)
            .cloned();
        view.rules = self.rules_with_unknown_terrain();
        // The chooser exposes which pantheons remain available, including
        // those taken by unmet civilizations, without exposing their owners.
        Arc::make_mut(&mut view.blocked_pantheons).extend(
            self.players
                .iter()
                .filter_map(|p| p.pantheon.as_deref())
                .map(Name::new),
        );
        // Precompute the handful of strategic resources not yet unlocked by
        // `pid` so every tile check is a few integer comparisons instead of a
        // `SpecMap` string hash per resource tile.
        let unrevealed_resources: Vec<Name> = self
            .rules
            .resources
            .iter()
            .filter(|(_, spec)| !self.unlocked(pid, &spec.tech, &spec.civic))
            .map(|(name, _)| *name)
            .collect();
        let own_cities: BTreeSet<u32> = self
            .cities
            .values()
            .filter(|c| c.owner == pid)
            .map(|c| c.id)
            .collect();
        // Owners can read their city's total loyalty rate even when the
        // population producing its pressure is outside their observations.
        // Capture that readback before removing hidden cities and rival data.
        view.observed_city_loyalty_per_turn = Arc::new(
            own_cities
                .iter()
                .map(|id| (*id, self.city_loyalty_per_turn(&self.cities[id])))
                .collect(),
        );
        // Build `view.cities` in bulk (one sort + one hash-table build) instead
        // of reindexing `IdMap` on every inserted city.
        let mut view_cities: Vec<(u32, City)> =
            Vec::with_capacity(own_cities.len() + remembered.len());
        for id in &own_cities {
            view_cities.push((*id, self.cities[id].clone()));
        }
        {
            let max_wall = Arc::make_mut(&mut view.observed_city_max_wall_hp);
            let strength = Arc::make_mut(&mut view.observed_city_strength);
            for city in remembered.values().filter(|c| c.owner != pid) {
                view_cities.push((city.id, public_city(city)));
                max_wall.insert(city.id, city.wall_max);
                if visible.contains(&city.pos) {
                    strength.insert(city.id, self.city_strength(city.id));
                }
            }
        }
        view.cities = view_cities.into_iter().collect();
        if view.cities.generation() == self.cities.generation() {
            // `Cities::from_iter` starts at generation 0; advance past a
            // matching generation on `self` so caches cloned from `self`
            // (e.g. healing/vision/suzerain stamps) never treat the redacted
            // roster as unchanged.
            let _ = view.cities.get_mut(&u32::MAX);
        }

        // Single pass over the map grid: record public world wonders, redact
        // fogged/unknown terrain and unrevealed resources, populate defending
        // districts on revealed foreign cities, and strip dangling borders into
        // unseen-border sets. Replaces five separate full-map scans.
        let mut built_wonders: Vec<Name> = Vec::new();
        let mut unseen_major_borders: Vec<Pos> = Vec::new();
        let mut closed_borders: Vec<Pos> = Vec::new();
        for tile in view.map.tiles.values_mut() {
            if let Some(wonder) = tile.wonder {
                built_wonders.push(wonder);
            }
            let pos = tile.pos;
            let is_visible = visible.contains(&pos);
            if is_visible {
                // Strategic resources below our discovery technology must not
                // become visible merely because the model knows their type.
                if !unrevealed_resources.is_empty()
                    && tile
                        .resource
                        .is_some_and(|resource| unrevealed_resources.contains(&resource))
                {
                    tile.resource = None;
                }
            } else if let Some(known_tile) = known(&pos) {
                *tile = known_tile.tile.clone();
                if !unrevealed_resources.is_empty()
                    && tile
                        .resource
                        .is_some_and(|resource| unrevealed_resources.contains(&resource))
                {
                    tile.resource = None;
                }
            } else {
                *tile = Tile::new(pos);
                tile.terrain = crate::name!("unknown");
                // A probe is an assumption, never knowledge of hidden terrain.
                continue;
            }
            if let Some(cid) = tile.owner_city {
                if let Some(city) = view.cities.get_mut(&cid) {
                    if city.owner != pid {
                        if let Some(kind) = tile.district.filter(|kind| {
                            self.district_has_defenses(*kind)
                                && !self.district_is_family(*kind, crate::name!("encampment"))
                        }) {
                            city.districts.insert(kind, pos);
                        }
                    }
                } else {
                    let owner = if is_visible {
                        self.cities.get(&cid).map(|c| c.owner)
                    } else {
                        known(&pos).and_then(|remembered| remembered.owner)
                    };
                    tile.owner_city = None;
                    if let Some(owner) = owner.filter(|owner| *owner != pid) {
                        if !self.players[owner].is_minor && !self.players[owner].is_barbarian {
                            unseen_major_borders.push(pos);
                        }
                        if !self.is_at_war(pid, owner) && !self.has_open_borders(pid, owner) {
                            closed_borders.push(pos);
                        }
                    }
                }
            }
        }
        // A finished World Wonder is public. Carry the set, never the owner,
        // on the world-unique block.
        Arc::make_mut(&mut view.host_unavailable_wonders).extend(
            self.cities
                .values()
                .flat_map(|city| city.wonders.keys().copied())
                .chain(built_wonders),
        );
        view.units.retain(|id, unit| {
            unit.owner == pid || (visible.contains(&unit.pos) && self.unit_visible_to(*id, pid))
        });
        for unit in view.units.values_mut().filter(|unit| unit.owner != pid) {
            // Seeing a unit is not access to its owner's investment ledger,
            // training infrastructure, levy expiry, or hidden escort handle.
            unit.damage_dealt = 0;
            unit.production_cost = 0.0;
            unit.xp_bonus_pct = 0.0;
            unit.free_upkeep = false;
            unit.extra_first_promotion = false;
            unit.linked_to = None;
            unit.levied_from = None;
            unit.levied_until = 0;
        }
        let foreign: Vec<_> = view
            .cities
            .values()
            .filter(|city| city.owner != pid)
            .map(|city| city.id)
            .collect();
        for cid in foreign {
            view.restore_other_defending_districts(cid);
        }
        {
            let host = Arc::make_mut(&mut view.host);
            host.unseen_city_owners.extend(
                self.cities
                    .values()
                    .filter(|city| {
                        self.has_met(pid, city.owner)
                            && !view
                                .cities
                                .get(&city.id)
                                .is_some_and(|seen| seen.owner == city.owner)
                    })
                    .map(|city| city.owner),
            );
            host.unseen_major_borders.extend(unseen_major_borders);
            host.closed_borders.extend(closed_borders);
        }
        let observed_military_power = Arc::make_mut(&mut view.observed_military_power);
        let observed_score = Arc::make_mut(&mut view.observed_score);
        let observed_public_empire_stats = Arc::make_mut(&mut view.observed_public_empire_stats);
        for other in 0..view.players.len() {
            if other == pid {
                continue;
            }
            let source = &self.players[other];
            let known = self.has_met(pid, other) || source.is_barbarian;
            let mut player = Player::new(
                other,
                if known { &source.civ } else { CIV_NAMES[0] },
                source.is_minor,
            );
            player.is_barbarian = source.is_barbarian;
            player.is_free_city = source.is_free_city;
            // The religion overview is global. Preserve its public founding
            // and belief pool while an unmet founder's civilization stays
            // anonymous, as LiveMirror::apply_player_religion does.
            player.religion = source.religion.clone();
            player.religion_beliefs = source.religion_beliefs.clone();
            if known {
                player.alive = source.alive;
                player.team = source.team;
                player.government = source.government.clone();
                player.borders_enforced = Some(self.enforces_borders(other));
                player.gold = source.gold;
                player.gold_per_turn = source.gold_per_turn;
                player.age = source.age.clone();
                player.pantheon = source.pantheon.clone();
                // The city-state panel exposes effective delegations (shipped
                // CityStates.lua:1458, GetTokensReceived), including Amani.
                // Rival governors stay private; copying raw placements would
                // erase their public bonus, invent ties and lose derived wars.
                // Enumerate minors: Puppeteer can contribute without a raw row.
                player.envoys = self
                    .players
                    .iter()
                    .filter(|minor| {
                        minor.is_minor && !minor.is_barbarian && self.has_met(pid, minor.id)
                    })
                    .filter_map(|minor| {
                        let count = self.envoys_at(other, minor.id);
                        (count > 0).then_some((minor.id, count))
                    })
                    .collect();
                player.dvp = source.dvp;
                player.diplomatic_favor = source.diplomatic_favor;
                // The victory panel exposes tourist counts, not the exact
                // hidden accumulators behind their next threshold. Counts
                // are provided through observed_public_empire_stats below.
                player.science_projects = source.science_projects.clone();
                player.exoplanet_distance = source.exoplanet_distance;
                // These are bilateral facts known by the observing party.
                player.friends_until = source
                    .friends_until
                    .iter()
                    .filter(|(p, _)| **p == pid)
                    .map(|(p, v)| (*p, *v))
                    .collect();
                player.open_borders_until = source
                    .open_borders_until
                    .iter()
                    .filter(|(p, _)| **p == pid)
                    .map(|(p, v)| (*p, *v))
                    .collect();
                player.alliances = source
                    .alliances
                    .iter()
                    .filter(|(p, _)| **p == pid)
                    .map(|(p, v)| (*p, v.clone()))
                    .collect();
            }
            // Not `view.players[other] = player`, which copies the seat it
            // is about to overwrite. See `Players::replace`.
            view.players.replace(other, player);
            if known {
                observed_military_power.insert(other, self.military_power(other));
                observed_score.insert(other, self.score(other));
                observed_public_empire_stats.insert(
                    other,
                    ObservedPublicEmpireStats {
                        city_count: self
                            .observed_public_empire_stats
                            .get(&other)
                            .and_then(|stats| stats.city_count)
                            .or_else(|| Some(self.player_city_ids(other).len())),
                        techs: Some(source.techs.len()),
                        tech_era: Some(self.player_tech_era(other)),
                        civics: Some(source.civics.len()),
                        foreign_tourists: Some(self.foreign_tourists(other).max(0) as usize),
                        domestic_tourists: Some(self.domestic_tourists(other).max(0) as usize),
                        science_victory_points: Some(self.science_victory_points(other)),
                        science_victory_points_needed: Some(
                            self.science_victory_points_needed(other),
                        ),
                        science_victory_points_per_turn: Some(self.exoplanet_speed(other)),
                        ..Default::default()
                    },
                );
            }
        }
        view.spies.retain(|_, spy| spy.owner == pid);
        view.routes.retain(|route| route.owner == pid);
        view.pending_deals
            .retain(|deal| deal.from == pid || deal.to == pid);
        view.active_trade_deals
            .retain(|deal| deal.from == pid || deal.to == pid);
        view.at_war.retain(|(a, b)| {
            *a == pid || *b == pid || (self.has_met(pid, *a) && self.has_met(pid, *b))
        });
        view.wars.clear();
        view.chronicle.concluded_wars = Default::default();
        view.chronicle.siege = Default::default();
        view.chronicle.unit_move_trails = Default::default();
        view.chronicle.nuclear_strikes = Default::default();
        view.barb_camps.retain(|pos, _| visible.contains(pos));
        for cooldown in view.barb_camps.values_mut() {
            // A visible camp does not disclose its next spawn countdown.
            *cooldown = 0;
        }
        view.barb_naval_camps.retain(|pos| visible.contains(pos));
        view.barb_camp_guards.clear();
        view.barb_scout_homes.clear();
        view.barb_raider_homes.clear();
        view.barb_scout_targets.clear();
        view.barb_camp_targets.clear();
        view.barb_alerted_until.clear();
        view.peace_treaties
            .retain(|(a, b), _| *a == pid || *b == pid);
        if let Some(congress) = view.congress.as_mut() {
            for resolution in &mut congress.resolutions {
                resolution.ballots.retain(|seat, _| *seat == pid);
            }
        }
        view.next_deal_id = view
            .pending_deals
            .iter()
            .map(|d| d.id)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        view.storms.clear();
        view.droughts.clear();
        view.fires.clear();
        view.log = Default::default();
        view.chronicle.events = Vec::new().into();
        // A simulator's future random stream is not observable in the game.
        view.seed = (self.turn as u64).wrapping_mul(0x9e3779b9) ^ pid as u64;
        view.rng = Rng::new(view.seed);
        // IDs are opaque execution handles. Preserve the allocator so actions
        // referring to a city founded earlier in this plan remain replayable.
        view.occ.clear();
        for unit in view.units.values() {
            view.occ.push(&view.map.tiles, unit.pos, unit.id);
        }
        view.city_by_pos.clear();
        for city in view.cities.values() {
            view.city_by_pos.insert(&view.map.tiles, city.pos, city.id);
        }
        // Unrevealed resources are hidden even on remembered terrain. Check
        // read-only first so `view.players[pid]` (an `Arc<Player>` carrying
        // thousands of remembered tiles) is not cloned unless a tile actually
        // needs redaction.
        if !unrevealed_resources.is_empty()
            && self.players[pid].remembered_tiles.values().any(|tile| {
                tile.tile
                    .resource
                    .is_some_and(|r| unrevealed_resources.contains(&r))
            })
        {
            for tile in view.players[pid].remembered_tiles.values_mut() {
                if tile
                    .tile
                    .resource
                    .is_some_and(|r| unrevealed_resources.contains(&r))
                {
                    tile.tile.resource = None;
                }
            }
        }
        view.grow_player_frontier(6);
        // Own gross strategic income is public (shipped Gathering Storm
        // TopPanel_Expansion2.lua:50-64), even when a source's infrastructure
        // is redacted. Preserve the reading, not foreign owned-tile ledgers.
        // Reconcile against the raw model: an inherited host adjustment may
        // already clamp to zero and cannot safely be adjusted a second time.
        // The modeled part remains live for own improvement counterfactuals.
        let strategic_income = self
            .rules
            .resources
            .iter()
            .filter(|(_, resource)| resource.class == "strategic")
            .map(|(&resource, _)| {
                (
                    resource,
                    self.strategic_resource_rate(pid, resource.as_str())
                        - view.modeled_strategic_resource_rate(pid, resource.as_str()),
                )
            })
            .collect();
        view.observed_strategic_income_adjustments =
            Arc::new(BTreeMap::from([(pid, strategic_income)]));
        // The player can read actual yields in its city panels and met rivals'
        // public Science/Culture totals even when a modifier depends on
        // off-screen infrastructure. Share one `view.query_memo()` across own
        // cities and all met rivals before writing the resulting corrections.
        let met_rivals: Vec<usize> = (0..view.players.len())
            .filter(|&other| other != pid && self.has_met(pid, other))
            .collect();
        let (modeled_own, modeled_rivals) = {
            let _memo = view.query_memo();
            let own: Vec<(u32, crate::rules::Yields)> = own_cities
                .iter()
                .map(|id| (*id, view.city_yields(*id)))
                .collect();
            let rivals: Vec<(usize, crate::rules::Yields)> = met_rivals
                .iter()
                .map(|&other| {
                    let mut modeled = view.player_yield_extras(other);
                    for id in view.player_city_ids(other) {
                        modeled.add(view.city_yields(id));
                    }
                    (other, modeled)
                })
                .collect();
            (own, rivals)
        };
        if !modeled_own.is_empty() {
            let city_adjustments = Arc::make_mut(&mut view.observed_city_yield_adjustments);
            for (id, modeled) in modeled_own {
                let observed = self.city_yields(id);
                let correction = city_adjustments.entry(id).or_default();
                correction.food += observed.food - modeled.food;
                correction.production += observed.production - modeled.production;
                correction.science += observed.science - modeled.science;
                correction.culture += observed.culture - modeled.culture;
                correction.gold += observed.gold - modeled.gold;
                correction.faith += observed.faith - modeled.faith;
            }
        }
        if !modeled_rivals.is_empty() {
            let yield_adjustments = Arc::make_mut(&mut view.observed_yield_adjustments);
            let mut majority_religions: Vec<(usize, String)> = Vec::new();
            for (other, modeled) in modeled_rivals {
                let mut observed = self.player_yield_extras(other);
                for id in self.player_city_ids(other) {
                    observed.add(self.city_yields(id));
                }
                let correction = yield_adjustments.entry(other).or_default();
                correction.science += observed.science - modeled.science;
                correction.culture += observed.culture - modeled.culture;
                if let Some(religion) = self.majority_religion_of(other) {
                    majority_religions.push((other, religion.to_string()));
                }
            }
            if !majority_religions.is_empty() {
                let observed_religion = Arc::make_mut(&mut view.observed_majority_religion);
                for (other, religion) in majority_religions {
                    observed_religion.insert(other, religion);
                }
            }
        }
        view.set_fog_memory(false);
        view
    }

    /// Domain-specific exploration priors, derived only from known terrain.
    ///
    /// Every decision view ends with this, and a seat builds up to three
    /// views a turn, so it runs a few thousand times a game. What has been
    /// reached is a table in the map's own order, one flag a tile: it used
    /// to be an ordered set of positions, filled with every known tile of
    /// the domain and then searched once for every neighbour the flood
    /// looked at, twice a call, and that was 2.5% of a gene-screen game
    /// (`docs/SIMULATOR_PERFORMANCE.md`, 2026-11-15).
    ///
    /// The flood itself is untouched, down to the tile writes it opens: the
    /// grid's epoch moves once for every `get_mut`, a cache elsewhere may
    /// compare that number, and the set this replaces decided which
    /// neighbours got one. `grow_player_frontier_by_ordered_set` is the old
    /// body, kept for the test that compares the two tile by tile and epoch
    /// for epoch.
    pub fn grow_player_frontier(&mut self, depth: u32) {
        for tile in self
            .map
            .tiles
            .values_mut()
            .filter(|t| t.terrain == "unknown")
        {
            tile.assumed_traversable = false;
            tile.assumed_navigable = false;
        }
        let mut seen = vec![false; self.map.tiles.len()];
        for water in [false, true] {
            seen.fill(false);
            // A tile the grid holds outside its own rectangle has no slot to
            // look a neighbour up by. No map the game builds has one; a
            // hand-built one that does keeps the ordered set for those tiles.
            let mut unslotted: BTreeSet<Pos> = BTreeSet::new();
            let mut edge: Vec<Pos> = Vec::new();
            for (index, tile) in self.map.tiles.values().enumerate() {
                if !self.rules.is_unknown(tile)
                    && self.rules.is_water(tile) == water
                    && (!water || self.rules.is_passable(tile))
                {
                    seen[index] = true;
                    edge.push(tile.pos);
                    if self.map.tiles.index_of(tile.pos) != Some(index) {
                        unslotted.insert(tile.pos);
                    }
                }
            }
            for _ in 0..depth {
                let mut next = Vec::new();
                for pos in edge {
                    for neighbour in self.map.neighbors(pos) {
                        let slot = self.map.tiles.index_of(neighbour);
                        let reached = match slot {
                            Some(index) => seen[index],
                            None => unslotted.contains(&neighbour),
                        };
                        if reached {
                            continue;
                        }
                        if let Some(tile) = self.map.tiles.get_mut(&neighbour) {
                            if tile.terrain != "unknown" {
                                continue;
                            }
                            if water {
                                tile.assumed_navigable = true;
                            } else {
                                tile.assumed_traversable = true;
                            }
                            // `get_mut` found the tile, so it has a slot.
                            if let Some(index) = slot {
                                seen[index] = true;
                            }
                            next.push(neighbour);
                        }
                    }
                }
                edge = next;
                if edge.is_empty() {
                    break;
                }
            }
        }
    }

    /// [`Self::grow_player_frontier`] as it was written first, with what has
    /// been reached held in an ordered set of positions. Test-only: it is
    /// what the table is compared against.
    #[cfg(test)]
    pub(crate) fn grow_player_frontier_by_ordered_set(&mut self, depth: u32) {
        for tile in self
            .map
            .tiles
            .values_mut()
            .filter(|t| t.terrain == "unknown")
        {
            tile.assumed_traversable = false;
            tile.assumed_navigable = false;
        }
        for water in [false, true] {
            let mut seen: BTreeSet<Pos> = self
                .map
                .tiles
                .values()
                .filter(|t| {
                    !self.rules.is_unknown(t)
                        && self.rules.is_water(t) == water
                        && (!water || self.rules.is_passable(t))
                })
                .map(|t| t.pos)
                .collect();
            let mut edge: Vec<Pos> = seen.iter().copied().collect();
            for _ in 0..depth {
                let mut next = Vec::new();
                for pos in edge {
                    for neighbour in self.map.neighbors(pos) {
                        if seen.contains(&neighbour) {
                            continue;
                        }
                        if let Some(tile) = self.map.tiles.get_mut(&neighbour) {
                            if tile.terrain != "unknown" {
                                continue;
                            }
                            if water {
                                tile.assumed_navigable = true;
                            } else {
                                tile.assumed_traversable = true;
                            }
                            seen.insert(neighbour);
                            next.push(neighbour);
                        }
                    }
                }
                edge = next;
                if edge.is_empty() {
                    break;
                }
            }
        }
    }
}

fn public_city(c: &RememberedCity) -> City {
    City {
        id: c.id,
        name: c.name.clone(),
        owner: c.owner,
        pos: c.pos,
        pop: c.pop,
        food: 0.0,
        production: 0.0,
        production_progress: Default::default(),
        strategic_resource_commitments: Default::default(),
        border_culture: 0.0,
        hp: c.hp,
        buildings: Vec::new(),
        products: Vec::new(),
        building_eras: Default::default(),
        pillaged_buildings: Default::default(),
        districts: Default::default(),
        wonders: Default::default(),
        owned_tiles: vec![c.pos],
        queue: Vec::new(),
        original_owner: c.original_owner,
        is_capital: c.is_capital,
        struck: false,
        extra_strikes_used: 0,
        wall_hp: c.wall_hp,
        encampment_hp: c.encampment_hp,
        encampment_wall_hp: c.encampment_wall_hp,
        encampment_struck: false,
        encampment_extra_strikes_used: 0,
        encampment_last_attacked: 0,
        encampment_pillaged: c.encampment_pillaged,
        defending_districts: c.defending_districts.clone(),
        last_attacked: 0,
        pressure: c.religion.iter().map(|r| (r.clone(), 100.0)).collect(),
        atheist_pressure: 0.0,
        loyalty: 100.0,
        free_city_pressure: Default::default(),
        captured_from: c.captured_from,
        religion_next_seen: None,
        occupied_from: c.occupied_from,
        occupation_grievance: None,
        reactor_age: 0,
        great_person_foreign_route_gold: 0.0,
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod colonial_war_tests;

#[cfg(test)]
mod envoy_readback_tests;

#[cfg(test)]
mod strategic_income_tests;
