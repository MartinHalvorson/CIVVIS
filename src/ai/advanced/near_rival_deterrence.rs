//! `near-rival-deterrence`: from live turn 30 to 80, while a met major at
//! peace has a city within [`DETERRENCE_NEAR_TILES`] of ours and our military
//! power is below its own, one idle or routine queue a turn trains a land
//! unit, never a siege unit (at most [`DETERRENCE_MAX_QUEUED`] in training),
//! until we stand level.
//! The early city floor's Settler, Builders, Walls, wonders and investments in
//! progress keep their queues.
//!
//! **Why (10-08 census, 76 live Emperor runs).** 35 wars opened between
//! turns 30 and 80; the AI declared 23 of them, and 12 of those 23 cost a city
//! within 30 turns (14 cities), the empire holding a median 4 at t75. Every
//! one of the 23 came at a power ratio of 1.32 or less (median 0.59), 22 below
//! parity. Over 6,757 rival-turns at peace the declaration rate falls with
//! our power: per 100 turns against a rival with a city within ten tiles,
//!
//! | our power / theirs | rival-turns | declared | per 100 |
//! |---|---:|---:|---:|
//! | < 0.5 | 394 | 5 | 1.27 |
//! | 0.5-0.7 | 597 | 6 | 1.01 |
//! | 0.7-0.9 | 652 | 5 | 0.77 |
//! | 0.9-1.1 | 488 | 2 | 0.41 |
//! | 1.1-1.5 | 478 | 1 | 0.21 |
//! | ≥ 1.5 | 671 | 0 | 0 |
//!
//! and no rival whose nearest city stood more than ten tiles off declared at
//! all (0 of 1,588). The seven-city openings held a median 1.02 of the near
//! rival's power over turns 35-55; the four-or-fewer openings 0.76. Walls and
//! units per city separated the rates far less than power did.
//!
//! Parity is the line: the rate halves from 0.7-0.9 to 0.9-1.1, and the cost of
//! the next band (1.5) is half again the army. The claim runs after the
//! early city floor's Settler and before the Prophet race and the routine
//! claims; the end-of-turn defence redirects keep the last word.
//!
//! `near-rival-deterrence-holds-late` carries the same claim, its holds and
//! its exemptions past the window at a lower target; see
//! `advanced/near_rival_deterrence_holds_late.rs`.
//! `near-rival-deterrence-opens-early` opens the window at live turn 10 and
//! counts a soldier at the capital's door as a neighbour; see
//! `advanced/near_rival_deterrence_opens_early.rs`.
//! `deterrence-waits-for-the-income` passes over a unit whose upkeep the
//! income cannot pay; see `advanced/deterrence_waits_for_the_income.rs`.

use super::near_rival_deterrence_holds_late::DeterrencePhase;
use super::*;

#[path = "native_duel_deterrence_first_campus.rs"]
mod native_duel_deterrence_first_campus;

/// A rival whose nearest known city stands within this many tiles of one of
/// ours is a neighbour. None farther declared in the census.
pub(crate) const DETERRENCE_NEAR_TILES: i32 = 10;

/// Our power against the strongest neighbour's the claim builds toward.
pub(crate) const DETERRENCE_RATIO: f64 = 1.0;

/// The window, in standard turns: 45 and 120 are live turns 30 and 80 at the
/// seat's Quick speed.
pub(crate) const DETERRENCE_START_STANDARD: u32 = 45;
pub(crate) const DETERRENCE_END_STANDARD: u32 = 120;

/// Land units in training at once under the claim.
pub(crate) const DETERRENCE_MAX_QUEUED: usize = 2;

/// The longest unit build, in standard turns, the claim will queue.
pub(crate) const DETERRENCE_MAX_BUILD: u32 = 18;

impl AdvancedAi {
    /// The strongest met major at peace with a known city within
    /// [`DETERRENCE_NEAR_TILES`] of ours, and its power. `None` with the
    /// gene off, outside the window, and with no such neighbour.
    pub(super) fn deterrence_threat(&self, g: &Game, pid: usize) -> Option<(usize, f64)> {
        // `near-rival-deterrence-holds-late`: past the window the late gene
        // answers the same neighbour. See
        // `advanced/near_rival_deterrence_holds_late.rs`.
        let phase = self.deterrence_phase(g)?;
        let ours: Vec<Pos> = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| g.cities[&cid].pos)
            .collect();
        if ours.is_empty() {
            return None;
        }
        g.players
            .iter()
            .filter(|other| {
                other.id != pid
                    && other.alive
                    && !other.is_minor
                    && !other.is_barbarian
                    && !other.is_free_city
                    && g.has_met(pid, other.id)
                    && !g.is_at_war(pid, other.id)
                    // `deterrence-trusts-a-friend`: see
                    // `advanced/deterrence_trusts_a_friend.rs`.
                    && !self.deterrence_spares_a_friend(g, pid, other.id)
                    // `four-faces-bars-the-surprise`: see
                    // `advanced/four_faces_bars_the_surprise.rs`.
                    && !self.four_faces_spares(g, pid, other.id)
                    // `near-rival-deterrence-holds-late-2`: past the window,
                    // only a neighbour outgrowing our army. See
                    // `advanced/near_rival_deterrence_holds_late_2.rs`.
                    && (phase != DeterrencePhase::Late
                        || self.deterrence_buildup_holds(g, other.id)
                        // `unfriendly-soldiers-make-a-neighbour`: its soldier
                        // at our door needs no buildup read.
                        || self.unfriendly_soldiers_at_the_door(g, pid, &ours, other.id))
            })
            .filter(|other| {
                Self::deterrence_city_near(g, &ours, other.id)
                    // `near-rival-deterrence-opens-early`: in the opening, a
                    // soldier at the capital's door makes a neighbour too. See
                    // `advanced/near_rival_deterrence_opens_early.rs`.
                    || (phase == DeterrencePhase::Opening
                        && self.deterrence_door_neighbour(g, other.id))
                    // `unfriendly-soldiers-make-a-neighbour`: an unfriendly
                    // major's soldier near one of our cities makes one too.
                    // See `advanced/unfriendly_soldiers_make_a_neighbour.rs`.
                    || self.unfriendly_soldiers_at_the_door(g, pid, &ours, other.id)
                    // `outgrown-army-holds-the-claims-2`: a neighbour
                    // outgrowing our army whose cities we cannot see within
                    // ten tiles. See
                    // `advanced/outgrown_army_holds_the_claims_2.rs`.
                    || self.outgrown_hidden_deterrence_neighbour(g, pid, &ours, other.id)
            })
            .map(|other| (other.id, g.military_power(other.id)))
            .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))
    }

    /// Whether the claim still wants the land unit at the head of `cid`'s
    /// queue: a neighbour still out-guns us.
    pub(super) fn deterrence_unit_holds(&self, g: &Game, pid: usize, item: &Item) -> bool {
        let Item::Unit { unit } = item else {
            return false;
        };
        if !Self::deterrence_land_unit(g, unit) {
            return false;
        }
        self.deterrence_threat(g, pid).is_some_and(|(_, theirs)| {
            g.military_power(pid) < self.deterrence_ratio(g) * theirs
                // `deterrence-stops-at-a-garrison`: out of reach, only a
                // garrisonless city's ranged garrison is held.
                && (!self.deterrence_out_of_reach(g, pid, theirs)
                    || Self::deterrence_garrison_head(g, pid, item))
        })
    }

    /// A land unit that can fight and is not a siege gun: a siege unit is a
    /// poor deterrent and no city defender.
    pub(super) fn deterrence_land_unit(g: &Game, unit: &Name) -> bool {
        g.rules.units.get(unit).is_some_and(|spec| {
            spec.class == "military"
                && !spec.siege
                && spec.domain.as_deref().is_none_or(|domain| domain == "land")
                && (spec.is_melee_capable() || spec.has_ranged_attack())
        })
    }

    /// Whether `cid`'s current queue head may give way to the deterrent.
    fn deterrence_may_displace(&self, g: &Game, pid: usize, cid: u32) -> bool {
        let Some(item) = g.cities[&cid].queue.first() else {
            return true;
        };
        // `deterrence-spares-the-faith-defence`: an uninvested district is
        // always displaceable, so a Holy Site re-queued every turn by the
        // religious defence never started while the deterrent took its slot.
        if self.deterrence_spares_the_faith_defence && Self::faith_defence_item(item) {
            return false;
        }
        let remaining =
            g.item_cost_for_city(pid, cid, item) - g.item_invested_production(cid, item);
        if remaining <= g.city_yields(cid).production {
            return false;
        }
        match item {
            Item::Building { building } => g.rules.buildings.get(building).is_some_and(|spec| {
                !spec.wonder
                    && !matches!(
                        building.as_str(),
                        "walls" | "medieval_walls" | "renaissance_walls"
                    )
            }),
            Item::District { .. } => g.item_invested_production(cid, item) <= 0.0,
            Item::Unit { unit } => matches!(unit.as_str(), "scout" | "trader"),
            _ => false,
        }
    }

    /// Whether `cid`'s queue is spared the deterrent: the city is under
    /// attack, the early city floor's Settler, Walls, a wonder or an
    /// investment in progress holds its head (`deterrence_may_displace`), or
    /// another claim's hold keeps the head. Shared by `near-rival-deterrence`
    /// and `near-rival-deterrence-holds-late`.
    pub(super) fn deterrence_spares_the_city(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
    ) -> bool {
        if plan.threatened_city == Some(cid)
            || self.early_settler_floor_holds(g, pid, cid, plan)
            || !self.deterrence_may_displace(g, pid, cid)
            || self.native_deterrence_spares_the_first_temple(g, pid, cid)
            // `nearly-built-keeps-its-queue`: a build a few turns from done
            // finishes first. See `advanced/nearly_built_keeps_its_queue.rs`.
            || self.nearly_built_holds(g, pid, cid)
        {
            return true;
        }
        // `outgrown-army-holds-the-claims`: against a neighbour outgrowing
        // our army, the economy claims' holds below spare no city. See
        // `advanced/outgrown_army_holds_the_claims.rs`.
        if self.outgrown_army_overrides_the_holds(g, pid) {
            return false;
        }
        // `culture-seat-builds-past-the-deterrent`: see
        // `advanced/culture_past_the_deterrent.rs`.
        self.deterrent_spares_the_culture_build(g, pid, cid, plan)
            || self.first_seowon_holds_parity(g, pid, cid, plan)
            || g.cities[&cid]
                .queue
                .first()
                .is_some_and(|head| self.bound_granary_holds(g, pid, cid, plan, head))
            || g.cities[&cid].queue.first().is_some_and(|head| {
                self.capped_aqueduct_holds(g, pid, cid, plan, head)
                    || self.capped_neighborhood_holds(g, pid, cid, plan, head)
            })
            || g.cities[&cid]
                .queue
                .first()
                .is_some_and(|head| self.producer_zone_claim_holds(g, pid, cid, plan, head))
            || g.cities[&cid]
                .queue
                .first()
                .is_some_and(|head| self.factory_claim_holds(g, pid, cid, plan, head))
            || g.cities[&cid]
                .queue
                .first()
                .is_some_and(|head| self.campus_building_claim_holds(g, pid, cid, plan, head))
            // `campus-and-library-before-the-claims`: its first Campus goes
            // first too.
            || g.cities[&cid]
                .queue
                .first()
                .is_some_and(|head| self.campus_and_library_holds(g, pid, cid, plan, head))
            // `domination-seat-raises-its-culture`: its Monument goes first
            // at peace.
            || g.cities[&cid]
                .queue
                .first()
                .is_some_and(|head| self.domination_monument_holds(g, pid, cid, plan, head))
    }

    /// Reserve a native founder’s first Temple only behind observed defenses.
    /// Cairo had a four-turn Temple and enough nearby units to cover it,
    /// but peacetime deterrence repeatedly displaced it because Cairo could
    /// train a new unit in one turn. No wartime or imminent attack override.
    /// Other eligible cities can still train the defender as usual.
    fn native_deterrence_spares_the_first_temple(&self, g: &Game, pid: usize, cid: u32) -> bool {
        let city = &g.cities[&cid];
        let Some(item @ Item::Building { building }) = city.queue.first() else {
            return false;
        };
        let temple = crate::name!("temple");
        if !g.building_is_family(*building, temple)
            || pid != crate::game::MIRRORED_SEAT
            || g.host_observed.is_empty()
            || g.is_arena()
            || g.difficulty != "deity"
            || g.map_script != crate::setup::MapScript::Continents
            || g.game_speed != crate::setup::GameSpeed::Online
            || crate::mirror::modeled_major_player_count(g) != 6
            || !g.victory_conditions.religious
            || !self.religion_seat_fields_apostles
            || self.active_victory_target(g) != Some(VictoryTarget::Religion)
            || city.hp < 160
        {
            return false;
        }
        if city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4 {
            return false;
        }
        let Some(turns) = g
            .host_production_turns(cid, item)
            .filter(|turns| turns.is_finite() && *turns > 0.0)
        else {
            return false;
        };
        let capacity = g.city_max_wall_hp(city);
        let paid_and_fortified = capacity >= 100
            && city.wall_hp * 4 >= capacity * 3
            && g.item_invested_production(cid, item) > 0.0
            && turns <= 6.0;
        // The wall-free exception is shorter and requires both a real field
        // screen and reliable power against the peacetime neighbor. Damaged
        // walls cannot be substituted for by this path.
        let short_screened = capacity == 0
            && turns <= 4.0
            && self.deterrence_threat(g, pid).is_some_and(|(_, theirs)| {
                theirs.is_finite() && theirs > 0.0 && g.military_power(pid) >= 0.75 * theirs
            });
        if !paid_and_fortified && !short_screened {
            return false;
        }
        let Some(faith) = g.players[pid].religion.as_deref() else {
            return false;
        };
        if g.city_religion(city) != Some(faith)
            || g.player_city_ids(pid).into_iter().any(|home| {
                g.cities[&home]
                    .buildings
                    .iter()
                    .any(|built| g.building_is_family(*built, temple))
            })
            || g.players.iter().any(|other| {
                other.id != pid
                    && other.alive
                    && !other.is_minor
                    && !other.is_barbarian
                    && !other.is_free_city
                    && g.is_at_war(pid, other.id)
            })
        {
            return false;
        }
        let mut ready = 0;
        let mut stopper = false;
        for unit in g.units.values() {
            let distance = g.wdist_capped(unit.pos, city.pos, 4);
            if distance > 4 || unit.hp <= 0 || g.is_embarked(unit) {
                continue;
            }
            let spec = &g.rules.units[unit.kind];
            if spec.class != "military" || spec.domain.as_deref().is_some_and(|d| d != "land") {
                continue;
            }
            if unit.owner == pid {
                if unit.hp < 60 || unit.linked_to.is_some() {
                    continue;
                }
                stopper |= distance <= 1 && spec.is_melee_capable() && !spec.siege;
                if distance <= 2
                    && spec.has_ranged_attack()
                    && !spec.siege
                    && spec.promotion_class != "recon"
                {
                    ready += 1;
                }
                continue;
            }
            if g.host_observed.contains(&unit.pos)
                && g.unit_visible_to(unit.id, pid)
                && (g.is_at_war(pid, unit.owner)
                    || g.players.get(unit.owner).is_some_and(|other| {
                        other.alive
                            && !other.is_minor
                            && !other.is_barbarian
                            && !other.is_free_city
                            && g.has_met(pid, other.id)
                            && !g.are_friends(pid, other.id)
                    }))
                && ((distance <= 2 && spec.is_melee_capable()) || spec.siege)
            {
                return false;
            }
        }
        ready >= 2 && (paid_and_fortified || stopper)
    }

    /// A Holy Site, Shrine or Temple: the queue items the religious defence
    /// (counterweight, sanctuary, founder) relies on.
    pub(super) fn faith_defence_item(item: &Item) -> bool {
        match item {
            Item::District { district, .. } => district.as_str() == "holy_site",
            Item::Building { building } => matches!(building.as_str(), "shrine" | "temple"),
            _ => false,
        }
    }

    /// See the module: one land unit in the city that trains it soonest while
    /// a neighbour out-guns us, then (`near-rival-deterrence-holds-late`
    /// only) the next tier of Walls. Exact no-op with both genes off.
    pub(super) fn claim_deterrence_unit(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        self.train_deterrence_unit(g, pid, plan);
        self.claim_late_deterrence_walls(g, pid, plan);
    }

    /// The unit leg of [`Self::claim_deterrence_unit`].
    fn train_deterrence_unit(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        let Some(phase) = self.deterrence_phase(g) else {
            return;
        };
        let Some((rival, theirs)) = self.deterrence_threat(g, pid) else {
            return;
        };
        let ours = g.military_power(pid);
        let ratio = self.deterrence_ratio(g);
        if ours >= ratio * theirs {
            return;
        }
        let city_ids = g.player_city_ids(pid);
        let queued = city_ids
            .iter()
            .filter(|cid| {
                matches!(
                    g.cities[*cid].queue.first(),
                    Some(Item::Unit { unit }) if Self::deterrence_land_unit(g, unit)
                )
            })
            .count();
        // `outgrown-army-holds-the-claims`: more at once under its alarm.
        if queued >= self.deterrence_max_queued(g, pid, city_ids.len()) {
            return;
        }
        let counts = self.counts(g, pid);
        let rival_cities: Vec<Pos> = g
            .cities
            .values()
            .filter(|city| city.owner == rival)
            .map(|city| city.pos)
            .collect();
        let max_turns = g.standard_duration(DETERRENCE_MAX_BUILD) as f64;
        // `deterrence-stops-at-a-garrison`: against twice our power or more,
        // a city with a ranged garrison trains no deterrent and one without
        // trains only that garrison.
        let out_of_reach = self.deterrence_out_of_reach(g, pid, theirs);
        let mut garrisoned = 0usize;
        // `deterrence-waits-for-the-income`: the first candidate the income
        // cannot pay for. `None` with the gene off.
        let mut unpaid = None;
        let mut best: Option<(f64, i32, u32, String)> = None;
        for &cid in &city_ids {
            if self.deterrence_spares_the_city(g, pid, cid, plan)
                // `near-rival-deterrence-holds-late`: a Culture seat's Theater
                // Square work keeps its queue past the window.
                || (phase == DeterrencePhase::Late && self.late_deterrent_spares_the_theater(g, cid))
            {
                continue;
            }
            if out_of_reach && Self::city_has_ranged_garrison(g, pid, cid) {
                garrisoned += 1;
                continue;
            }
            let pick = if out_of_reach {
                Self::garrison_shooter_for(g, pid, cid).map(|unit| unit.to_string())
            } else {
                // `best_military`'s ranged pick is the highest ranged
                // strength, so a Catapult beat an Archer: when the army is due
                // a ranged unit the deterrent is the strongest non-siege
                // shooter, or the melee pick when none can be trained.
                self.base
                    .combined_arms_unit(g, pid, cid, counts.melee, counts.ranged)
                    .and_then(|unit| {
                        if !g
                            .rules
                            .units
                            .get(&Name::new(&unit))
                            .is_some_and(|spec| spec.has_ranged_attack())
                        {
                            return Some(unit);
                        }
                        Self::garrison_shooter_for(g, pid, cid)
                            .map(|unit| unit.to_string())
                            .or_else(|| self.base.best_military(g, pid, cid, Some(false)))
                    })
            };
            let Some(unit) = pick.filter(|unit| Self::deterrence_land_unit(g, &Name::new(unit)))
            else {
                continue;
            };
            let item = Item::Unit {
                unit: Name::new(&unit),
            };
            if !g.can_produce(pid, cid, &item) {
                continue;
            }
            let turns = g.host_production_turns(cid, &item).unwrap_or_else(|| {
                g.item_cost_for_city(pid, cid, &item) / g.city_yields(cid).production.max(0.5)
            });
            if turns > max_turns {
                continue;
            }
            // `deterrence-waits-for-the-income`: at peace, a unit whose upkeep
            // the income cannot pay is not trained. See
            // `advanced/deterrence_waits_for_the_income.rs`.
            if let Some(shortfall) = self.deterrent_income_shortfall(g, pid, cid, &item, plan) {
                unpaid.get_or_insert((cid, unit, shortfall));
                continue;
            }
            let home = g.cities[&cid].pos;
            let border = rival_cities
                .iter()
                .map(|pos| g.wdist(home, *pos))
                .min()
                .unwrap_or(i32::MAX);
            if best.as_ref().is_none_or(|(old, old_border, old_city, _)| {
                turns + 1e-9 < *old
                    || ((turns - old).abs() <= 1e-9 && (border, cid) < (*old_border, *old_city))
            }) {
                best = Some((turns, border, cid, unit));
            }
        }
        let Some((turns, _, cid, unit)) = best else {
            if let Some((cid, unit, shortfall)) = unpaid {
                self.note_deterrent_waits(g, rival, cid, &unit, shortfall);
            }
            if out_of_reach && garrisoned > 0 {
                think!(self.journal(), Military, Detail,
                    "No deterrent against {}: it is out of reach", g.players[rival].civ;
                    "deterrence-stops-at-a-garrison: {theirs:.0} power against our {ours:.0}, \
                     {:.1}x or more; {garrisoned} of our cities already hold a ranged garrison",
                    super::deterrence_stops_at_a_garrison::DETERRENCE_OUT_OF_REACH);
            }
            return;
        };
        if let Some((item, campus_turns)) =
            self.native_deterrence_first_campus(g, pid, rival, cid, plan, &Name::new(&unit))
        {
            if g.apply(pid, &Action::Produce { city: cid, item }).is_ok() {
                think!(self.journal(), Economy, Decision,
                    "{} takes a {campus_turns:.0}-turn first Campus instead of another Archer", g.cities[&cid].name;
                    "the native capital has an intact wall, a healthy ranged garrison and ground screen, no close enemy and a severe technology gap");
                return;
            }
        }
        let displaced = g.cities[&cid].queue.first().cloned();
        // `near-rival-deterrence-opens-early`: why this gene, not the opening
        // gene alone, armed the claim. `None` with the gene off.
        let early = (phase == DeterrencePhase::Opening)
            .then(|| self.deterrence_opens_early_reason(g, pid, rival))
            .flatten();
        // `unfriendly-soldiers-make-a-neighbour`: why this gene armed the
        // claim. `None` with the gene off.
        let door = self.unfriendly_door_reason(g, pid, rival);
        // `outgrown-army-holds-the-claims-2`: why that version armed the
        // claim. `None` with it off.
        let hidden = self.outgrown_hidden_deterrence_reason(g, pid, rival);
        let item = Item::Unit {
            unit: Name::new(&unit),
        };
        if g.apply(pid, &Action::Produce { city: cid, item }).is_ok() {
            if let Some(reason) = hidden {
                think!(self.journal(), Military, Decision,
                "{} trains a deterrent against {}, out of sight", g.cities[&cid].name, g.players[rival].civ;
                "outgrown-army-holds-the-claims-2: {} for {ours:.0} power against their \
                 {theirs:.0}; {reason}",
                unit.replace('_', " "));
            }
            if let Some(reason) = door {
                think!(self.journal(), Military, Decision,
                "{} answers {}'s soldiers at our door", g.cities[&cid].name, g.players[rival].civ;
                "unfriendly-soldiers-make-a-neighbour: {} for {ours:.0} power against their \
                 {theirs:.0}; {reason}",
                unit.replace('_', " "));
            }
            if let Some(reason) = early {
                think!(self.journal(), Military, Decision,
                "{} trains a deterrent against {}", g.cities[&cid].name, g.players[rival].civ;
                "near-rival-deterrence-opens-early: {} for {ours:.0} power against their \
                 {theirs:.0}, {reason}; {turns:.1} turns{}{}",
                unit.replace('_', " "),
                displaced.map_or(String::new(), |item| format!(
                    "; {} keeps its progress", Self::plain_item(&item))),
                if out_of_reach {
                    "; deterrence-stops-at-a-garrison: out of reach, a ranged garrison only"
                } else {
                    ""
                });
                return;
            }
            if phase == DeterrencePhase::Late {
                think!(self.journal(), Military, Decision,
                "{} trains a deterrent against {}", g.cities[&cid].name, g.players[rival].civ;
                "near-rival-deterrence-holds-late: {} for {ours:.0} power against their \
                 {theirs:.0}, target {:.0} ({ratio:.1} of theirs), a city within \
                 {DETERRENCE_NEAR_TILES} tiles; {turns:.1} turns{}",
                unit.replace('_', " "),
                ratio * theirs,
                displaced.map_or(String::new(), |item| format!(
                    "; {} keeps its progress", Self::plain_item(&item))));
                return;
            }
            think!(self.journal(), Military, Decision,
            "{} trains a deterrent against {}", g.cities[&cid].name, g.players[rival].civ;
            "near-rival-deterrence: {} for {ours:.0} power against their {theirs:.0}, a city \
             within {DETERRENCE_NEAR_TILES} tiles; {turns:.1} turns{}{}",
            unit.replace('_', " "),
            displaced.map_or(String::new(), |item| format!(
                "; {} keeps its progress", Self::plain_item(&item))),
            if out_of_reach {
                "; deterrence-stops-at-a-garrison: out of reach, a ranged garrison only"
            } else {
                ""
            });
        }
    }
}

#[cfg(test)]
mod tests;
