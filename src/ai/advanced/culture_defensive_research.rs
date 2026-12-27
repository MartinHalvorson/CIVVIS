//! Shared warning for research and production: a visible stronger land
//! attacker within reach of an unwalled city or original capital, or a
//! hostile stronger rival holding a nearby city we founded.

use super::{
    AdvancedAi, GrandStrategy, StrategicPlan, VictoryTarget, IMMINENT_ATTACK_STRENGTH_RATIO,
};
use crate::game::{Action, Game, Item, MIRRORED_SEAT};
use crate::name::Name;

#[allow(non_snake_case)]
#[inline(always)]
fn DUEL_CAPITAL_GUN_TILES() -> i32 { crate::ai::knobs::i(502, 8) }
#[allow(non_snake_case)]
#[inline(always)]
fn DUEL_CAPITAL_ESCORT_TILES() -> i32 { crate::ai::knobs::i(501, 6) }
#[allow(non_snake_case)]
#[inline(always)]
fn DUEL_CAPITAL_BATTERY_GUN_TILES() -> i32 { crate::ai::knobs::i(498, 6) }
#[allow(non_snake_case)]
#[inline(always)]
fn DUEL_CAPITAL_BATTERY_GUN_STEPS() -> usize { crate::ai::knobs::z(497, 4) }
#[allow(non_snake_case)]
#[inline(always)]
fn DUEL_CAPITAL_BATTERY_MOBILE_TILES() -> i32 { crate::ai::knobs::i(499, 10) }
#[allow(non_snake_case)]
#[inline(always)]
fn DUEL_CAPITAL_ARMOR_TILES() -> i32 { crate::ai::knobs::i(496, 4) }
#[allow(non_snake_case)]
#[inline(always)]
fn DUEL_CAPITAL_ARMOR_DRY_STEPS() -> usize { crate::ai::knobs::z(493, 4) }
#[allow(non_snake_case)]
#[inline(always)]
fn DUEL_CAPITAL_ARMOR_POWER_RATIO() -> f64 { crate::ai::knobs::f(495, 1.4) }
#[allow(non_snake_case)]
#[inline(always)]
fn DUEL_CAPITAL_ARMOR_MARGIN() -> f64 { crate::ai::knobs::f(494, 5.0) }
#[allow(non_snake_case)]
#[inline(always)]
fn DUEL_PEACE_ARMOR_TILES() -> i32 { crate::ai::knobs::i(519, 7) }
#[allow(non_snake_case)]
#[inline(always)]
fn DUEL_PEACE_ARMOR_STEPS() -> usize { crate::ai::knobs::z(518, 8) }
#[allow(non_snake_case)]
#[inline(always)]
fn DUEL_PEACE_ARMOR_COUNT() -> usize { crate::ai::knobs::z(516, 4) }
#[allow(non_snake_case)]
#[inline(always)]
fn DUEL_PEACE_ARMOR_MARGIN() -> f64 { crate::ai::knobs::f(517, 12.0) }
#[allow(non_snake_case)]
#[inline(always)]
fn DUEL_CAPITAL_WALL_RESEARCH_TURNS() -> f64 { crate::ai::knobs::f(504, 3.0) }
#[allow(non_snake_case)]
#[inline(always)]
fn DUEL_CAPITAL_WALL_BUILD_TURNS() -> f64 { crate::ai::knobs::f(503, 4.0) }
#[allow(non_snake_case)]
#[inline(always)]
fn TRUCE_FRONTIER_TILES() -> i32 { crate::ai::knobs::i(1767, 6) }
#[allow(non_snake_case)]
#[inline(always)]
fn TRUCE_FRONTIER_POWER_RATIO() -> f64 { crate::ai::knobs::f(1766, 1.35) }
#[allow(non_snake_case)]
#[inline(always)]
fn TRUCE_WALL_RESEARCH_TURNS() -> f64 { crate::ai::knobs::f(1769, 4.0) }
#[allow(non_snake_case)]
#[inline(always)]
fn TRUCE_WALL_BUILD_TURNS() -> f64 { crate::ai::knobs::f(1768, 5.0) }

impl AdvancedAi {
    fn native_duel_wall_profile(&self, g: &Game, pid: usize) -> bool {
        let v = &g.victory_conditions;
        pid == MIRRORED_SEAT
            && !g.host_observed.is_empty()
            && g.game_speed == crate::setup::GameSpeed::Online
            && v.domination
            && v.score
            && !v.science
            && !v.culture
            && !v.diplomatic
            && !v.religious
            && crate::mirror::modeled_major_player_count(g) == 2
    }

    fn native_duel_next_wall(g: &Game, wall_city: u32) -> Option<(u32, Item, Name)> {
        let city = &g.cities[&wall_city];
        let (building, tech) = match g.observed_city_max_wall_hp.get(&wall_city).copied()? {
            100 if city.buildings.contains(&crate::name!("walls")) => {
                (crate::name!("medieval_walls"), crate::name!("castles"))
            }
            200 if city.buildings.contains(&crate::name!("medieval_walls")) => (
                crate::name!("renaissance_walls"),
                crate::name!("siege_tactics"),
            ),
            _ => return None,
        };
        (city.hp > 0 && !city.buildings.contains(&building)).then_some((
            wall_city,
            Item::Building { building },
            tech,
        ))
    }

    /// A replacement capital or Urban Defenses cannot open a lower tier.
    fn native_duel_next_capital_wall(&self, g: &Game, pid: usize) -> Option<(u32, Item, Name)> {
        if !self.native_duel_wall_profile(g, pid) {
            return None;
        }
        let capital = Self::capital_watch_city(g, pid)?;
        // `duel-war-learns-the-castle-3`: an unwalled capital's first tier,
        // Ancient Walls behind Masonry. `None` with the gene off. See
        // `advanced/duel_war_learns_the_castle_3.rs`.
        Self::native_duel_next_wall(g, capital)
            .or_else(|| self.duel_castle_3_ancient_wall(g, capital))
    }

    /// Being at peace does not put the captured frontier back in our hands.
    /// At Istanbul, Rome held Ankara six tiles out for 43 turns before
    /// reopening the war. The host quoted 95 Science to Castles during the
    /// gap, but the first order came a turn before the capital fell.
    /// Use only the current hostile relation, paired power readings, and
    /// a nearby city with our original founder on its banner. The host's
    /// rival-city list reports current owners for revealed city plots; we
    /// don't need a live firing view of the town to prepare our own wall.
    fn native_duel_truce_frontier_warning(g: &Game, pid: usize, cid: u32, tech: Name) -> bool {
        if g.is_at_war(pid, 1) || tech != crate::name!("castles") {
            return false;
        }
        let rival = &g.players[1];
        if !matches!(
            rival
                .observed_diplomatic_state
                .get(&pid)
                .map(String::as_str),
            Some("UNFRIENDLY" | "DENOUNCED")
        ) {
            return false;
        }
        let (Some(&ours), Some(&theirs)) = (
            g.observed_military_power.get(&pid),
            g.observed_military_power.get(&rival.id),
        ) else {
            return false;
        };
        if !ours.is_finite()
            || !theirs.is_finite()
            || ours <= 0.0
            || theirs < TRUCE_FRONTIER_POWER_RATIO() * ours
        {
            return false;
        }
        let center = g.cities[&cid].pos;
        g.cities.values().any(|city| {
            city.owner == rival.id
                && city.original_owner == pid
                && g.wdist_capped(center, city.pos, TRUCE_FRONTIER_TILES()) <= TRUCE_FRONTIER_TILES()
        })
    }

    /// A currently seen, healthy gun with an approach to firing range and a
    /// separate nearby taker. A field gun at a distant frontier, a lone
    /// scout, and an empire-wide strength deficit are not capital sieges.
    /// When the armies are closer to parity, keep the existing queues until
    /// the gun itself reaches the last step before its firing position. The
    /// same close warning is required to stop work on an active technology.
    fn native_duel_capital_column(g: &Game, cid: u32, interrupting_research: bool) -> bool {
        let center = g.cities[&cid].pos;
        let strength = g.city_strength(cid);
        let local = |unit: &&crate::game::Unit| {
            unit.owner == 1
                && unit.hp >= 40
                && g.host_observed.contains(&unit.pos)
                && g.wdist_capped(unit.pos, center, DUEL_CAPITAL_GUN_TILES())
                    <= DUEL_CAPITAL_GUN_TILES()
                && !g.is_embarked(unit)
        };
        let land = |spec: &crate::rules::UnitSpec| {
            spec.class == "military" && matches!(spec.domain.as_deref(), None | Some("land"))
        };
        let takers: Vec<_> = g
            .units
            .values()
            .filter(local)
            .filter(|unit| {
                let spec = &g.rules.units[unit.kind];
                land(spec)
                    && spec.is_melee_capable()
                    && g.wdist_capped(unit.pos, center, DUEL_CAPITAL_ESCORT_TILES())
                        <= DUEL_CAPITAL_ESCORT_TILES()
            })
            .map(|unit| unit.id)
            .take(2)
            .collect();
        let ordinary_column = !takers.is_empty()
            && g.units.values().filter(local).any(|gun| {
                let spec = &g.rules.units[gun.kind];
                land(spec)
                    && (spec.bombard_strength >= strength - 10.0 && spec.siege
                        || spec.ranged_attack_strength() >= strength + 15.0)
                    && takers.iter().any(|taker| *taker != gun.id)
                    && g.route_distance(gun.id, center, spec.range.max(1))
                        .is_some_and(|steps| {
                            steps <= 1
                                || (!interrupting_research
                                    && steps <= DUEL_CAPITAL_GUN_TILES() as usize
                                    && g.military_power(1) >= 1.25 * g.military_power(0).max(1.0))
                        })
            });
        ordinary_column || (interrupting_research && Self::native_duel_capital_battery(g, cid))
    }

    /// A stronger enemy's two visible siege guns can start shelling while
    /// their mounted escort is still closing. On turn 133 of the Zulu
    /// replay, two Artillery were five and six tiles out and the Tank was
    /// ten tiles out. Two turns later the Tank and the leading gun were
    /// both at the walls. Waiting for that escort leaves no build lead.
    fn native_duel_capital_battery(g: &Game, cid: u32) -> bool {
        if g.military_power(1) < 1.25 * g.military_power(0).max(1.0) {
            return false;
        }
        let center = g.cities[&cid].pos;
        let strength = g.city_strength(cid);
        let observed_land = |unit: &&crate::game::Unit| {
            let spec = &g.rules.units[unit.kind];
            unit.owner == 1
                && unit.hp >= 40
                && g.host_observed.contains(&unit.pos)
                && !g.is_embarked(unit)
                && spec.class == "military"
                && matches!(spec.domain.as_deref(), None | Some("land"))
        };
        g.units
            .values()
            .filter(observed_land)
            .filter(|gun| {
                let spec = &g.rules.units[gun.kind];
                spec.siege
                    && spec.bombard_strength >= strength - 10.0
                    && g.wdist_capped(gun.pos, center, DUEL_CAPITAL_BATTERY_GUN_TILES())
                        <= DUEL_CAPITAL_BATTERY_GUN_TILES()
                    && g.route_distance(gun.id, center, spec.range.max(1))
                        .is_some_and(|steps| steps <= DUEL_CAPITAL_BATTERY_GUN_STEPS())
            })
            .take(2)
            .count()
            == 2
            && g.units.values().filter(observed_land).any(|escort| {
                let spec = &g.rules.units[escort.kind];
                !spec.siege
                    && spec.promotion_class != "recon"
                    && spec.is_melee_capable()
                    && g.unit_max_moves(escort.id) >= 3.0
                    && g.wdist_capped(escort.pos, center, DUEL_CAPITAL_BATTERY_MOBILE_TILES())
                        <= DUEL_CAPITAL_BATTERY_MOBILE_TILES()
                    && g.route_distance(escort.id, center, 1)
                        .is_some_and(|steps| steps < DUEL_CAPITAL_BATTERY_MOBILE_TILES() as usize)
            })
    }

    /// Armour can take the capital without a separate gun. In the native
    /// Deity Mongolia duel (134733Z t136), Qaraqorum could build Medieval
    /// Walls in two turns on an idle queue. Three healthy Russian Tanks were
    /// three, three and four tiles out, with 85 strength against the capital's
    /// observed 76. No visible siege gun qualified. The existing gun-only
    /// warning left the Ancient Walls in place until Qaraqorum fell on t150.
    fn native_duel_capital_armor(g: &Game, cid: u32) -> bool {
        let city = &g.cities[&cid];
        let pid = city.owner;
        if g.difficulty != "deity"
            || g.map_script != crate::setup::MapScript::Pangaea
            || !g.is_at_war(pid, 1)
        {
            return false;
        }
        let (Some(&ours), Some(&theirs), Some(&defense)) = (
            g.observed_military_power.get(&pid),
            g.observed_military_power.get(&1),
            g.observed_city_strength.get(&cid),
        ) else {
            return false;
        };
        if !ours.is_finite()
            || ours <= 0.0
            || !theirs.is_finite()
            || theirs < DUEL_CAPITAL_ARMOR_POWER_RATIO() * ours
            || !defense.is_finite()
            || defense <= 0.0
        {
            return false;
        }
        g.units
            .values()
            .filter(|unit| {
                unit.owner == 1
                    && unit.hp >= 70
                    && g.host_observed.contains(&unit.pos)
                    && g.wdist_capped(unit.pos, city.pos, DUEL_CAPITAL_ARMOR_TILES())
                        <= DUEL_CAPITAL_ARMOR_TILES()
            })
            .filter(|unit| {
                let spec = &g.rules.units[unit.kind];
                spec.promotion_class == "heavy_cavalry"
                    && spec.is_melee_capable()
                    && matches!(spec.domain.as_deref(), None | Some("land"))
                    && !g.is_embarked(unit)
                    && g.unit_strength(unit, false) >= defense + DUEL_CAPITAL_ARMOR_MARGIN()
            })
            .filter(|unit| {
                // An occupied first step can clear before a two-turn wall
                // finishes. A water crossing or mountain detour is not the
                // same immediate ground threat. Keep this route search local.
                g.dry_road_steps(unit.id, city.pos, 1, DUEL_CAPITAL_ARMOR_DRY_STEPS())
                    .contains_key(&unit.pos)
            })
            .take(2)
            .count()
            == 2
    }

    /// Bogotá already knew Castles, but waited until the declaration to use
    /// its four-turn wall quote. Four healthy Cuirassiers had been seen
    /// six to seven tiles out in Ayutthaya, which Germany could cross as
    /// suzerain. Check local strength and a dry route from the actual
    /// staging plots. Their army's empire-wide score was lower than ours.
    fn native_duel_peace_armor_approach(g: &Game, pid: usize, cid: u32) -> bool {
        use std::collections::{BTreeSet, VecDeque};

        let Some(&defense) = g.observed_city_strength.get(&cid) else {
            return false;
        };
        if !defense.is_finite() || defense <= 0.0 {
            return false;
        }
        let center = g.cities[&cid].pos;
        let mut cavalry: BTreeSet<_> = g
            .units
            .values()
            .filter(|unit| {
                unit.owner == 1
                    && unit.hp >= 70
                    && g.host_observed.contains(&unit.pos)
                    && g.wdist_capped(unit.pos, center, DUEL_PEACE_ARMOR_TILES())
                        <= DUEL_PEACE_ARMOR_TILES()
            })
            .filter(|unit| {
                let spec = &g.rules.units[unit.kind];
                spec.promotion_class == "heavy_cavalry"
                    && spec.is_melee_capable()
                    && matches!(spec.domain.as_deref(), None | Some("land"))
                    && spec.moves >= 4.0
                    && !g.is_embarked(unit)
                    && g.unit_strength(unit, false) >= defense + DUEL_PEACE_ARMOR_MARGIN()
            })
            .map(|unit| unit.pos)
            .collect();
        if cavalry.len() < DUEL_PEACE_ARMOR_COUNT() {
            return false;
        }
        // Walk the hypothetical wartime road without pretending that
        // third-party borders open. A rival's observed suzerainty already
        // gives it access, while a city center is not part of the route.
        let mut visited = BTreeSet::from([center]);
        let mut road = VecDeque::from([(center, 0)]);
        let mut reached = 0;
        while let Some((at, steps)) = road.pop_front() {
            if cavalry.remove(&at) {
                reached += 1;
                if reached >= DUEL_PEACE_ARMOR_COUNT() {
                    return true;
                }
            }
            if steps == DUEL_PEACE_ARMOR_STEPS() {
                continue;
            }
            for next in g.nbrs(at) {
                if !visited.insert(next)
                    || (!g.players[pid].explored.contains(&next)
                        && !g.host_observed.contains(&next))
                    || g.city_at(next).is_some()
                    || g.unseen_major_borders.contains(&next)
                {
                    continue;
                }
                if g.map.get(next).is_some_and(|tile| {
                    g.rules.is_passable(tile)
                        && !g.rules.is_water(tile)
                        && tile.owner_city.is_none_or(|owner_city| {
                            g.cities.get(&owner_city).is_some_and(|city| {
                                let owner = city.owner;
                                owner == pid
                                    || owner == 1
                                    || (g.players.get(owner).is_some_and(|player| player.is_minor)
                                        && g.suzerain_of(owner) == Some(1))
                            })
                        })
                }) {
                    road.push_back((next, steps + 1));
                }
            }
        }
        false
    }

    /// When a Bombard appeared in the Khmer duel, the capital had Ancient
    /// Walls and 40 Gold. The host later priced the local Archer upgrade at
    /// 125 Gold. Native Castles had 95 science left. Prefer a legal,
    /// quick fortification with an attainable production bill to a distant
    /// wing. In the Zulu duel (20261203T024601Z), two Artillery reached
    /// Ulundi on turn 135 with Radio two science ticks away. Waiting for its
    /// empty slot delayed Castles to turn 137 and the capital fell on 140.
    /// Bank an unrelated tech that isn't finishing this turn when the gun is
    /// already at the door or a supported battery is closing. A lone distant
    /// gun still takes only an idle slot.
    pub(super) fn native_duel_capital_wall_research(&self, g: &Game, pid: usize) -> Option<Name> {
        let (cid, wall, tech) = self.native_duel_next_capital_wall(g, pid)?;
        let truce_warning = Self::native_duel_truce_frontier_warning(g, pid, cid, tech);
        // `duel-war-learns-the-castle-2`: a rival fielding at least our power
        // whose engines or war party stand near the capital calls the next
        // tier at peace too. `None` with the gene off. See
        // `advanced/duel_war_learns_the_castle_2.rs`.
        let castle_2 = self.duel_castle_2_limits(g, pid, cid, tech, truce_warning);
        if !g.is_at_war(pid, 1) && !truce_warning && castle_2.is_none() {
            return None;
        }
        if g.players[pid].techs.contains(&tech) || g.host_can_research(pid, tech) != Some(true) {
            return None;
        }
        let science = Self::war_science_per_turn(g, pid);
        let interrupting_research = if let Some(current) = g.players[pid].research.as_deref() {
            if current == tech.as_str()
                || g.host_remaining_research_cost(pid, Name::new(current))? <= science
            {
                return None;
            }
            true
        } else {
            false
        };
        let research = (g.host_remaining_research_cost(pid, tech)? / science)
            .ceil()
            .max(1.0);
        // The native build quote becomes available only after the unlock.
        // Before then use the speed-scaled rules cost and this city's yield.
        let build = (g.item_cost_for_city(pid, cid, &wall) / g.city_yields(cid).production).ceil();
        // `duel-war-learns-the-castle`: at war with a rival fielding at least
        // our power, Castles may be further off and needs no sighting. `None`
        // with the gene off. See `advanced/duel_war_learns_the_castle.rs`.
        let war_reach = self
            .duel_war_castle_limits(g, pid, tech, truce_warning)
            .or(castle_2);
        let (research_limit, build_limit) = if truce_warning {
            (TRUCE_WALL_RESEARCH_TURNS(), TRUCE_WALL_BUILD_TURNS())
        } else if let Some(limits) = war_reach {
            limits
        } else {
            (
                DUEL_CAPITAL_WALL_RESEARCH_TURNS(),
                DUEL_CAPITAL_WALL_BUILD_TURNS(),
            )
        };
        if research > research_limit
            || !build.is_finite()
            || build <= 0.0
            || build > build_limit
            || f64::from(g.max_turns.saturating_sub(g.turn)) <= research + build
        {
            return None;
        }
        let air = crate::name!("advanced_flight");
        if !g.players[pid].techs.contains(&air)
            && Self::war_remaining_research_cost(g, pid, air) / science <= research + build
        {
            return None;
        }
        (truce_warning
            || war_reach.is_some()
            || Self::native_duel_capital_column(g, cid, interrupting_research)
            || Self::native_duel_capital_armor(g, cid))
        .then_some(tech)
    }

    /// Complete the research-to-production handoff with a real host menu
    /// quote. Never replace an invested defender that the host says will
    /// already complete at least as soon as the wall.
    pub(super) fn claim_native_duel_capital_wall(
        &self,
        g: &mut Game,
        pid: usize,
    ) -> Option<(u32, Item)> {
        let (cid, wall, tech) = self.native_duel_next_capital_wall(g, pid)?;
        let truce_warning = Self::native_duel_truce_frontier_warning(g, pid, cid, tech);
        let at_war = g.is_at_war(pid, 1);
        let peace_armor = !at_war
            && !truce_warning
            && tech == crate::name!("castles")
            && g.difficulty == "deity"
            && g.map_script == crate::setup::MapScript::Pangaea
            && g.peace_treaty_until(pid, 1).is_none()
            && matches!(
                g.players[1]
                    .observed_diplomatic_state
                    .get(&pid)
                    .map(String::as_str),
                Some("UNFRIENDLY" | "DENOUNCED")
            );
        // `duel-war-learns-the-castle-2`: see the research goal above. `false`
        // with the gene off.
        let castle_2 = self
            .duel_castle_2_limits(g, pid, cid, tech, truce_warning)
            .is_some();
        if !at_war && !truce_warning && !peace_armor && !castle_2 {
            return None;
        }
        if !g.players[pid].techs.contains(&tech) {
            return None;
        }
        let committed = g.cities[&cid].queue.first();
        if committed == Some(&wall)
            && g.item_invested_production(cid, &wall) > 0.0
            && Self::production_commitment_is_legal(g, pid, cid, &wall)
        {
            return Some((cid, wall));
        }
        // The prewar opportunity is an empty queue. Leave standing civilian
        // and military production alone, even against the verified column.
        if peace_armor && !castle_2 && committed.is_some() {
            return None;
        }
        let turns = g.host_production_turns(cid, &wall)?;
        let build_limit = if truce_warning {
            TRUCE_WALL_BUILD_TURNS()
        } else if castle_2 {
            super::duel_war_learns_the_castle_2::DUEL_CASTLE_2_BUILD_TURNS()
        } else {
            DUEL_CAPITAL_WALL_BUILD_TURNS()
        };
        if !(0.0 < turns && turns <= build_limit)
            || turns >= f64::from(g.max_turns.saturating_sub(g.turn))
            || !g.can_produce(pid, cid, &wall)
        {
            return None;
        }
        let warning = if peace_armor && Self::native_duel_peace_armor_approach(g, pid, cid) {
            "four stronger armoured units can reach the capital by dry land".to_string()
        } else if peace_armor && !castle_2 {
            return None;
        } else if truce_warning {
            "a stronger hostile rival holds one of our original cities near the capital".to_string()
        } else if Self::native_duel_capital_column(g, cid, false) {
            "a visible gun and escort approach".to_string()
        } else if Self::native_duel_capital_armor(g, cid) {
            "multiple stronger armoured units have a short dry approach".to_string()
        } else if castle_2 {
            Self::duel_castle_2_warning(g, pid, cid)
        } else {
            return None;
        };
        // Use the peace window without throwing away paid troop training or
        // a civilian build the host says will finish this turn.
        if let Some(item) = committed.filter(|item| {
            (truce_warning || (castle_2 && !at_war))
                && **item != wall
                && g.item_invested_production(cid, item) > 0.0
                && Self::production_commitment_is_legal(g, pid, cid, item)
                && (matches!(item, Item::Unit { .. } | Item::Formation { .. })
                    || g.host_production_turns(cid, item)
                        .is_some_and(|eta| (0.0..=1.0).contains(&eta)))
        }) {
            return Some((cid, item.clone()));
        }
        if let Some(item) = committed.filter(|item| {
            Self::active_queue_answers_siege(g, item)
                && g.item_invested_production(cid, item) > 0.0
                && Self::production_commitment_is_legal(g, pid, cid, item)
                && g.host_production_turns(cid, item).is_none_or(|remaining| {
                    !remaining.is_finite() || remaining <= 0.0 || remaining <= turns
                })
        }) {
            return Some((cid, item.clone()));
        }
        if committed != Some(&wall) {
            g.apply(
                pid,
                &Action::Produce {
                    city: cid,
                    item: wall.clone(),
                },
            )
            .ok()?;
            crate::think!(self.journal(), Military, Decision,
                "{} raises {}", g.cities[&cid].name, Self::plain_item(&wall);
                "native duel capital fortification: {warning}; the host quotes {turns:.0} production turns");
        }
        Some((cid, wall))
    }

    pub(super) fn defensive_walls_research_goal(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> Option<Name> {
        let masonry = crate::name!("masonry");
        // `capital-walls-before-the-surprise`: a stronger neighbour at peace
        // whose soldiers stood near the unwalled original capital unlocks the
        // walls before it declares, on any victory target; the wartime
        // triggers below come too late for a 2-4 turn capture. See
        // `advanced/capital_walls_before_the_surprise.rs`.
        if !g.players[pid].techs.contains(&masonry)
            && self.capital_walls_research_threat(g, pid).is_some()
        {
            return Some(masonry);
        }
        let target = self.active_victory_target(g);
        if !self.victory_planning
            || !matches!(
                target,
                Some(VictoryTarget::Culture | VictoryTarget::Domination)
            )
            || g.players[pid].techs.contains(&masonry)
        {
            return None;
        }
        let unwalled: Vec<_> = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|cid| g.city_max_wall_hp(&g.cities[cid]) == 0)
            .collect();
        if unwalled.is_empty() {
            return None;
        }
        // Preserve the Culture recovery warning and give a recovering
        // Domination empire the same chance to unlock its first defenses.
        if plan.strategy == GrandStrategy::Recovery && g.at_war_with_a_major(pid) {
            return Some(masonry);
        }
        // Research and construction need lead time. A visible land attacker
        // that overmatches an unwalled center and has a short route to its
        // approach is already a reason to unlock walls, even when terrain or
        // screening units keep it out of this turn's attack envelope.
        if target == Some(VictoryTarget::Domination) {
            let visible = g.player_vision_frame(pid);
            if unwalled
                .into_iter()
                .any(|cid| Self::strong_attacker_approaches_unwalled_city(g, pid, cid, &visible))
            {
                return Some(masonry);
            }
        }
        None
    }

    /// Shared warning for research and production: a visible stronger land
    /// attacker can reach an unwalled city's approach within four route steps.
    /// This is lead time for defense, not a prediction of its arrival turn.
    pub(super) fn strong_attacker_approaches_unwalled_city(
        g: &Game,
        pid: usize,
        cid: u32,
        visible: &crate::world::TileBits,
    ) -> bool {
        if g.cities
            .get(&cid)
            .is_none_or(|city| g.city_max_wall_hp(city) > 0)
        {
            return false;
        }
        Self::strong_attacker_approaches_city(g, pid, cid, visible, 4)
    }

    /// The same visible, reachable strength warning also protects a walled
    /// original capital during a major war. A six-step warning gives its
    /// production queue lead time against a mounted attacker while leaving
    /// the ordinary unwalled-city threshold at four steps.
    pub(super) fn strong_attacker_approaches_city(
        g: &Game,
        pid: usize,
        cid: u32,
        visible: &crate::world::TileBits,
        max_steps: usize,
    ) -> bool {
        let Some(city) = g.cities.get(&cid).filter(|city| city.owner == pid) else {
            return false;
        };
        let defense = g.city_strength(cid).max(1.0);
        g.units.values().any(|unit| {
            let spec = &g.rules.units[unit.kind];
            unit.owner != pid
                && g.is_at_war(pid, unit.owner)
                && spec.class == "military"
                && spec.is_melee_capable()
                && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
                && g.map
                    .get(unit.pos)
                    .is_some_and(|tile| !g.rules.is_water(tile))
                && g.wdist(city.pos, unit.pos) <= max_steps as i32
                && g.sees(visible, unit.pos)
                && g.unit_visible_to(unit.id, pid)
                && crate::game::effective_strength(g.unit_strength(unit, false), unit.hp)
                    >= defense * IMMINENT_ATTACK_STRENGTH_RATIO()
                && g.route_distance(unit.id, city.pos, 1)
                    .is_some_and(|steps| steps <= max_steps)
        })
    }
}

mod frontier_wall;

#[cfg(test)]
mod tests;
