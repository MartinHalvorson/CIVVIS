//! Builders: what a Builder improves next, and whether a city should train
//! another.
//!
//! `builder_step` plays a Builder's turn, and `best_improvement` chooses what
//! it lays. The backlog is what is left to do (`has_builder_work`,
//! `unimproved_worked_tiles`), set against the charges already covering it
//! (`builder_charge_cover`), which decides whether a city trains the next one
//! (`worked_backlog_builder`, `worked_backlog_claim_turns`).
//!
//! Moved verbatim out of the `impl BasicAi` block in `ai.rs` (2026-11-06).
//! Methods the rest of `ai` calls are `pub(super)`, the same reach a private
//! method of `ai` had; the code is otherwise unchanged.

use super::*;

impl BasicAi {
    /// Whether this empire has any tile left for a Builder to work on: an
    /// improvement to lay or a pillaged one to repair. Builders were produced
    /// to a flat quota per city regardless, so an empire that had improved
    /// everything it owned kept paying for Builders that then stood on a tile
    /// for the rest of the game - the audit counted nearly two hundred of
    /// them across six games, some idle from turn 25 to the end.
    pub(crate) fn has_builder_work(g: &Game, pid: usize) -> bool {
        // Every owned tile asks the same empire-wide questions of the same
        // empire; hold a memo scope over the whole sweep.
        let _memo = g.query_memo();
        g.player_city_ids(pid).into_iter().any(|cid| {
            g.cities[&cid].owned_tiles.iter().any(|pos| {
                let repairable = g
                    .map
                    .get(*pos)
                    .is_some_and(|tile| tile.pillaged && tile.improvement.is_some());
                repairable || g.has_valid_builder_improvement(pid, *pos)
            })
        })
    }

    /// Worked tiles across the empire that stand unimproved (or pillaged)
    /// and could take a Builder's improvement. See
    /// `builder_before_the_army_3`.
    pub(crate) fn unimproved_worked_tiles(g: &Game, pid: usize) -> usize {
        g.unimproved_worked_tiles(pid)
    }

    /// [`BasicAi::unimproved_worked_tiles`] for one city.
    pub(crate) fn unimproved_worked_tiles_in(g: &Game, pid: usize, cid: u32) -> usize {
        g.city_unimproved_worked_tiles(pid, cid)
    }

    /// Builder charges `pid` holds on Builders in the field, plus the charges
    /// each Builder its cities have queued will carry.
    pub(crate) fn builder_charge_cover(g: &Game, pid: usize) -> i32 {
        let in_hand: i32 = g
            .player_unit_ids(pid)
            .into_iter()
            .filter_map(|uid| g.units.get(&uid))
            .filter(|unit| unit.kind.as_str() == "builder")
            .map(|unit| unit.charges.max(0))
            .sum();
        let queued = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|cid| {
                matches!(
                    g.cities[cid].queue.first(),
                    Some(Item::Unit { unit }) if unit == "builder"
                )
            })
            .count() as i32;
        in_hand + queued * g.builder_charges(pid).max(1)
    }

    /// See `builders_cover_the_worked_backlog`: a backlog at least this many
    /// times the charges in hand and queued is running away from them, and
    /// the Builder may take up to `WORKED_BACKLOG_RUNAWAY_MAX_TURNS`.
    pub(super) const WORKED_BACKLOG_RUNAWAY_RATIO: f64 = 2.0;
    /// See `WORKED_BACKLOG_RUNAWAY_RATIO`, in standard turns. Live G383
    /// (civvis-20261008T102717Z) left Builders to cities of 3-4 Production
    /// whose Builder took 7-10 Online turns against the six of
    /// `WORKED_BACKLOG_BUILDER_MAX_TURNS`, while the backlog grew from 11
    /// worked tiles at t63 to 25 at t97 against 0-8 charges.
    pub(super) const WORKED_BACKLOG_RUNAWAY_MAX_TURNS: u32 = 15;

    /// See `builders_cover_the_worked_backlog`: the backlog, the cover and the
    /// turns when `cid` should train a Builder for the unimproved worked
    /// tiles: the charges in hand and queued cover less than
    /// `WORKED_BACKLOG_COVER` of them, at most one Builder per city, from a
    /// city that finishes one within `WORKED_BACKLOG_BUILDER_MAX_TURNS`
    /// (`WORKED_BACKLOG_RUNAWAY_MAX_TURNS` while the backlog runs away).
    pub(super) fn worked_backlog_builder(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        n_cities: usize,
        builders: usize,
    ) -> Option<(usize, i32, f64)> {
        if n_cities < 2 || builders >= n_cities {
            return None;
        }
        let city = &g.cities[&cid];
        let threatened = self.plan_threatened_city == Some(cid)
            || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4);
        if threatened {
            return None;
        }
        let backlog = Self::unimproved_worked_tiles(g, pid);
        // `prod-tiles-call-the-builders`: the quota in charges. Off, it is
        // `WORKED_BACKLOG_COVER` of `backlog`, and the gates below are the
        // stock ones. See `ai/prod_tiles_call_the_builders.rs`.
        let (wanted, production) = self.worked_backlog_charges_wanted(g, pid, backlog);
        let cover = Self::builder_charge_cover(g, pid);
        // A peaceful empire with zero Builder charges in hand or queued that
        // already owns a revealed, unimproved power-grid strategic deposit
        // (Coal, Oil, or Uranium — e.g., Tundra/Desert Oil no citizen works
        // yet) needs a Builder even when worked tiles are already improved.
        // Scoped to power fuels at peace so early wartime Horses/Iron never
        // divert military production.
        let at_major_war = g.at_war.iter().any(|&(a, b)| {
            let other = if a == pid {
                b
            } else if b == pid {
                a
            } else {
                return false;
            };
            let p = &g.players[other];
            p.alive && p.is_major()
        });
        let unworked_strategic_need = cover == 0
            && !at_major_war
            && g.player_city_ids(pid).into_iter().any(|other_cid| {
                g.cities[&other_cid].owned_tiles.iter().any(|&pos| {
                    g.map.get(pos).is_some_and(|t| {
                        t.resource
                            .as_deref()
                            .is_some_and(|r| matches!(r, "coal" | "oil" | "uranium"))
                    }) && Self::unopened_strategic_source(g, pos)
                        && g.has_valid_builder_improvement(pid, pos)
                })
            });
        // `the-worked-backlog-gets-its-builder-first`: a backlog two or more
        // tiles ahead of the charges wants a Builder whatever the quota below
        // says. Always false with the gene off, which leaves the stock gates.
        // See `ai/advanced/the_worked_backlog_gets_its_builder_first.rs`.
        if !self.worked_backlog_runs_ahead(backlog, cover) && !unworked_strategic_need {
            if production.is_none() && backlog < Self::WORKED_BACKLOG_MIN_TILES {
                return None;
            }
            if production.is_some()
                && wanted < Self::WORKED_BACKLOG_MIN_TILES as f64 * Self::WORKED_BACKLOG_COVER
            {
                return None;
            }
            if production.is_none()
                && f64::from(cover) >= backlog as f64 * Self::WORKED_BACKLOG_COVER
            {
                return None;
            }
            if production.is_some() && f64::from(cover) >= wanted {
                return None;
            }
        }
        let builder = Item::Unit {
            unit: crate::name!("builder"),
        };
        if !g.can_produce(pid, cid, &builder) {
            return None;
        }
        // On, the runaway reading compares the quota with the cover in the
        // same charge units the stock rule uses: a backlog twice the cover is
        // a quota `2 x WORKED_BACKLOG_COVER` times it.
        let runaway = match production {
            None => backlog as f64 >= f64::from(cover) * Self::WORKED_BACKLOG_RUNAWAY_RATIO,
            Some(_) => {
                wanted
                    >= f64::from(cover)
                        * Self::WORKED_BACKLOG_RUNAWAY_RATIO
                        * Self::WORKED_BACKLOG_COVER
            }
        };
        let max_turns = if runaway {
            Self::WORKED_BACKLOG_RUNAWAY_MAX_TURNS
        } else {
            Self::WORKED_BACKLOG_BUILDER_MAX_TURNS
        };
        let turns = Self::unit_build_turns(g, pid, cid, "builder");
        (turns <= g.standard_duration(max_turns) as f64).then_some((backlog, cover, turns))
    }

    /// See `builders_cover_the_worked_backlog`: the turns `cid` takes to train
    /// the backlog's Builder when an idle queue is offered to it ahead of the
    /// controller's other idle-queue claims, under the same gates `pick_item`
    /// puts ahead of the step: a siege or barbarian answer, an emergency
    /// defence and a due Settler all keep the queue.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn worked_backlog_claim_turns(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        n_cities: usize,
        settlers: usize,
        builders: usize,
        military: usize,
    ) -> Option<f64> {
        self.worked_backlog_claim_turns_when_armed(
            self.builders_cover_the_worked_backlog,
            g,
            pid,
            cid,
            n_cities,
            settlers,
            builders,
            military,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn worked_backlog_claim_turns_when_armed(
        &self,
        armed: bool,
        g: &Game,
        pid: usize,
        cid: u32,
        n_cities: usize,
        settlers: usize,
        builders: usize,
        military: usize,
    ) -> Option<f64> {
        if !armed || self.minor || self.barb {
            return None;
        }
        let at_major_war = g.at_war_with_a_major(pid);
        let alarm =
            self.barbarian_tactics && self.barbarian_local_alarm_for_controller(g, pid, cid);
        if ((at_major_war || alarm) && military < n_cities.max(1))
            || self.besieged_city_item(g, pid, cid).is_some()
            || (self.barbarian_defense_item(g, pid, cid).is_some()
                && Self::barbarians_keep_the_queue(g, cid))
            || self.settler_due(g, pid, cid, n_cities, settlers)
        {
            return None;
        }
        self.worked_backlog_builder(g, pid, cid, n_cities, builders)
            .map(|(_, _, turns)| turns)
    }

    /// A raider this close to a city keeps the backlog's Builder out of its
    /// queue. Of 614 live Deity Builders first seen on turns 25-70, those with
    /// the nearest raider 3 to 6 tiles off made 2.7 of their 2.9 improvements
    /// and 8% were lost with work left, against 2.9 of 3.0 and 4% with none in
    /// 6 tiles. Within 2 tiles 16% were lost and the first improvement took
    /// 7.7 turns instead of 3.6.
    const BACKLOG_BUILDER_RAID_RADIUS: i32 = 2;

    /// Whether a city that wants a defender against barbarians keeps its queue
    /// from the backlog's Builder: a raider at the walls, a soldier in
    /// training, or an idle queue the defender is about to take. A city that
    /// spends the alarm on a Granary or a district is not defending itself.
    pub(super) fn barbarians_keep_the_queue(g: &Game, cid: u32) -> bool {
        let city = &g.cities[&cid];
        let defending = match city.queue.first() {
            None => true,
            Some(Item::Unit { unit } | Item::Formation { unit, .. }) => {
                g.unit_kind_is_military(*unit)
            }
            Some(_) => false,
        };
        defending
            || g.units.values().any(|unit| {
                Self::is_barbarian_raider(g, unit)
                    && g.wdist(unit.pos, city.pos) <= Self::BACKLOG_BUILDER_RAID_RADIUS
            })
    }

    /// Whether the Granary `item` at the head of `cid` waits for the backlog's
    /// Builder: nothing is paid into it yet and the charges in hand and queued
    /// cover a third of the unimproved worked tiles or less. Both cost about
    /// the same, and a Builder improves three tiles that citizens already work.
    /// `own` is the charges of a Builder this city has at the head of its queue
    /// in the Granary's place, 0 when the Granary itself is there.
    ///
    /// Replayed at every third turn from 34 to 61 of 75 live Deity games (740
    /// turns), a Builder was wanted on 225 turns and every city refused it on
    /// 221. With this and [`Self::barbarians_keep_the_queue`] the turns that
    /// order a Builder rise from 59 to 90. In 300 paired engine games, where
    /// raiders seldom come near and the case is rare, nothing fell measurably
    /// to turn 120.
    pub(crate) fn granary_waits_for_the_builder(
        g: &Game,
        pid: usize,
        cid: u32,
        item: &Item,
        own: i32,
    ) -> bool {
        matches!(item, Item::Building { building } if *building == "granary")
            && g.item_invested_production(cid, item) <= 0.0
            && (Self::builder_charge_cover(g, pid) - own) * 3
                <= Self::unimproved_worked_tiles(g, pid) as i32
    }

    pub(super) fn best_improvement(g: &Game, pos: Pos, options: &[Name]) -> Option<Name> {
        let resource = g.map.get(pos).and_then(|tile| tile.resource);
        options
            .iter()
            .map(|&name| {
                let spec = &g.rules.improvements[name];
                let works_resource = resource
                    .as_ref()
                    .is_some_and(|resource| spec.resources.iter().any(|r| r == resource));
                let yields = spec.yields.production * 3.0
                    + spec.yields.food * 2.0
                    + spec.yields.science * 3.0
                    + spec.yields.culture * 3.0
                    + spec.yields.gold * 2.0
                    + spec.yields.faith
                    + spec.housing * 2.0;
                (works_resource, yields, name)
            })
            .max_by(|(ar, ay, a), (br, by, b)| {
                ar.cmp(br)
                    .then(ay.partial_cmp(by).unwrap_or(Ordering::Equal))
                    .then_with(|| b.cmp(a))
            })
            .map(|(_, _, name)| name)
    }

    /// The district (Aztec) or early Wonder (Qin) beside or under a Builder
    /// that its next charge should pay for.
    pub(super) fn charge_job(g: &Game, pid: usize, uid: u32) -> Option<(u32, Pos)> {
        let live = pid == crate::game::MIRRORED_SEAT && !g.host_observed.is_empty();
        if g.owns_civ_unique(pid, "Aztec") {
            // This priority was measured against native Aztec play. Keep the
            // standalone and frozen controllers' existing job order. The shared
            // game action still supports builders in every rules-engine game.
            return live
                .then(|| {
                    Self::charge_pays_for(
                        g,
                        pid,
                        uid,
                        0.2,
                        Game::aztec_district_contribution_target,
                    )
                })
                .flatten();
        }
        g.owns_civ_unique(pid, "China")
            .then(|| Self::charge_pays_for(g, pid, uid, 0.15, Game::first_emperor_site))
            .flatten()
    }

    /// A site within a step can turn a charge into a genuine turn of progress.
    /// Compare the full contribution, `share` of the cost, with the cost of
    /// replacing the charge, and don't take a Builder off an unimproved key
    /// resource.
    fn charge_pays_for(
        g: &Game,
        pid: usize,
        uid: u32,
        share: f64,
        site: fn(&Game, usize, u32) -> Option<Pos>,
    ) -> Option<(u32, Pos)> {
        let builder = g.units.get(&uid)?;
        if builder.charges <= 0 || builder.moves_left <= 0.0 || builder.linked_to.is_some() {
            return None;
        }
        if g.map.tiles.get(&builder.pos).is_some_and(|tile| {
            tile.improvement.is_none()
                && tile.resource.is_some_and(|resource| {
                    matches!(
                        g.rules.resources[resource].class.as_str(),
                        "luxury" | "strategic"
                    )
                })
        }) {
            return None;
        }
        let replacement = g.item_cost_for(
            pid,
            &Item::Unit {
                unit: crate::name!("builder"),
            },
        ) / f64::from(g.builder_charges(pid).max(1));
        g.player_city_ids(pid)
            .into_iter()
            .filter_map(|cid| {
                let pos = site(g, pid, cid)?;
                let distance = g.wdist(builder.pos, pos);
                if distance > 1 || (distance != 0 && builder.moves_left < 2.0) {
                    return None;
                }
                let city = &g.cities[&cid];
                let item = city.queue.first()?;
                let gain = g.item_cost_for_city(pid, cid, item) * share;
                let remaining = g.item_remaining_cost_for_city(pid, cid, item);
                let income = (g.city_yields(cid).production
                    * g.item_prod_mult(pid, cid, Some(item)))
                .max(1.0);
                if !gain.is_finite()
                    || remaining < gain
                    || gain + f64::EPSILON < income.max(replacement)
                {
                    return None;
                }
                Some((distance, gain / income, cid, pos))
            })
            .min_by(|a, b| {
                a.0.cmp(&b.0)
                    .then_with(|| b.1.total_cmp(&a.1))
                    .then_with(|| a.2.cmp(&b.2))
            })
            .map(|(_, _, cid, pos)| (cid, pos))
    }

    pub(super) fn builder_step(&self, g: &mut Game, pid: usize, uid: u32) -> bool {
        let upos = g.units[&uid].pos;
        let project = g
            .player_city_ids(pid)
            .into_iter()
            .filter_map(|city| {
                g.project_contribution_target(pid, city)
                    .map(|position| (g.wdist(upos, position), position, city))
            })
            .min();
        if let Some((_, position, city)) = project {
            if upos == position && g.can_contribute_project(pid, uid, city) {
                return g
                    .apply(pid, &Action::ContributeProject { unit: uid, city })
                    .is_ok();
            }
            if self.step_toward(g, pid, uid, position) {
                return true;
            }
        }
        if let Some((city, pos)) = Self::charge_job(g, pid, uid) {
            if pos == upos
                && g.can_contribute_district(pid, uid, city)
                && g.apply(pid, &Action::ContributeDistrict { unit: uid, city })
                    .is_ok()
            {
                return true;
            }
            if pos != upos && self.step_toward(g, pid, uid, pos) {
                return true;
            }
        }
        if g.repairable_improvement_owner(upos) == Some(pid) {
            return g
                .apply(pid, &Action::RepairImprovement { unit: uid })
                .is_ok();
        }
        let imps: Vec<Name> = g.valid_builder_improvements(pid, upos);
        if let Some(improvement) = Self::best_improvement(g, upos, &imps) {
            return g
                .apply(
                    pid,
                    &Action::Improve {
                        unit: uid,
                        improvement,
                    },
                )
                .is_ok();
        }
        // Nearest-first is the right default for ordinary tiles, but an
        // unopened strategic deposit is not an ordinary tile: until one is
        // mined the empire accumulates none of the material that every modern
        // unit costs to train and to upgrade into, so those tiles are taken
        // before anything else regardless of distance.
        let mut best: Option<(bool, i32, Pos)> = None;
        {
            // Read-only sweep of the whole empire's tiles: a memo scope makes
            // the empire-wide questions each tile asks cost one answer, not one
            // per tile. The borrow checker rejects the guard if anything in
            // here starts mutating.
            let _memo = g.query_memo();
            for cid in g.player_city_ids(pid) {
                for &pos in &g.cities[&cid].owned_tiles {
                    // ⚠⚠ A PILLAGED IMPROVEMENT IS WORK, AND THIS SWEEP COULD
                    // NOT SEE IT. Repair was handled above for the tile the
                    // Builder already stands on and nowhere else, so a razed
                    // farm across the empire was never a destination: the
                    // Builder had to wander onto it by accident. Meanwhile
                    // `has_builder_work` — the gate that decides whether to
                    // *build* a Builder — counts exactly that tile, so the
                    // empire trained Builders for work its Builders could not
                    // walk to.
                    //
                    // Counted over three 250-turn six-player games before this:
                    // Builders reached a decision with no target 3,704 times,
                    // and on 508 of those `has_builder_work` said there was
                    // work. A pillaged tile also earns nothing until it is
                    // repaired, so it is the one kind of work with a running
                    // cost.
                    let urgent = Self::unopened_strategic_source(g, pos);
                    let d = g.wdist(upos, pos);
                    let candidate = (!urgent, d, pos);
                    if best.is_some_and(|b| candidate >= b) {
                        continue;
                    }
                    let repairable = g.map.get(pos).is_some_and(|tile| {
                        tile.pillaged
                            && tile.improvement.is_some()
                            && tile
                                .owner_city
                                .and_then(|city| g.cities.get(&city))
                                .is_some_and(|city| city.owner == pid)
                    });
                    if repairable
                        || (g.has_valid_builder_improvement(pid, pos) && g.has_ground_to_work(pos))
                    {
                        best = Some(candidate);
                    }
                }
            }
        }
        let Some((_, _, site)) = best else {
            return false;
        };
        // A peak is improved from the tile beside it.
        if g.stands_to_work(uid, site) {
            let options = g.valid_builder_improvements(pid, site);
            return Self::best_improvement(g, site, &options).is_some_and(|improvement| {
                let order = g.improve_order(uid, improvement, site);
                g.apply(pid, &order).is_ok()
            });
        }
        g.ground_to_work(uid, site)
            .is_some_and(|ground| self.step_toward(g, pid, uid, ground))
    }

    /// Whether this tile holds a strategic deposit that is not yet connected
    /// by the improvement which harvests it.
    pub(crate) fn unopened_strategic_source(g: &Game, pos: Pos) -> bool {
        let Some(tile) = g.map.get(pos) else {
            return false;
        };
        let Some(resource) = tile.resource.as_deref() else {
            return false;
        };
        let Some(spec) = g.rules.resources.get(resource) else {
            return false;
        };
        spec.class == "strategic" && tile.improvement.as_deref() != Some(spec.improvement.as_str())
    }
}
