//! Screen a native capital's Statue from a visible armoured siege before war.

use super::*;

const REACH: i32 = 4;
const MAX_DRY_STEPS: u8 = 5;
#[allow(non_snake_case)]
#[inline(always)]
fn REARM_TURNS() -> f64 { crate::ai::knobs::f(1340, 3.0) }
#[allow(non_snake_case)]
#[inline(always)]
fn ATTACKER_POWER_EDGE() -> f64 { crate::ai::knobs::f(72, 1.4) }
#[allow(non_snake_case)]
#[inline(always)]
fn ARMOR_MATCHUP() -> f64 { crate::ai::knobs::f(63, 10.0) }
#[allow(non_snake_case)]
#[inline(always)]
fn COUNTER_STRENGTH_SLACK() -> f64 { crate::ai::knobs::f(359, 20.0) }

impl AdvancedAi {
    /// Maya's turn-136 Statue had a 12-turn quote and a three-turn Pike and
    /// Shot alternative. England already showed a Tank and Artillery in
    /// range despite an ordinary friendly attitude, attacked on t142, and
    /// took the walled capital after t143. The emergency Musketman was still
    /// in training. Use a credible dry siege approach, not the attitude
    /// label, to reserve one short anti-armour build. Preserve the wonder's
    /// saved production and all existing actual-war and match-point rules.
    pub(super) fn screen_native_statue_before_war(&self, g: &mut Game, pid: usize) -> bool {
        let Some((capital, rival, unit, turns)) = self.native_statue_screen_choice(g, pid) else {
            return false;
        };
        if g.apply(
            pid,
            &Action::Produce {
                city: capital,
                item: Item::Unit { unit },
            },
        )
        .is_err()
        {
            return false;
        }
        think!(self.journal(), Military, Decision,
            "The Statue's capital trains its anti-armour screen";
            "{}'s mounted capturer and siege gun can reach {} on dry ground; the host quotes {} in {turns:.0} turns and the Statue keeps its work",
            g.players[rival].civ, g.cities[&capital].name, plain(unit.as_str()));
        true
    }

    fn native_statue_screen_choice(&self, g: &Game, pid: usize) -> Option<(u32, usize, Name, f64)> {
        if pid != crate::game::MIRRORED_SEAT
            || !self.watched_capital_trains_its_defender
            || g.host_observed.is_empty()
            || g.difficulty != "deity"
            || g.game_speed != crate::setup::GameSpeed::Online
            || g.map_script != crate::setup::MapScript::Continents
            || !g.victory_conditions.diplomatic
            || g.players[pid].dvp >= 16
        {
            return None;
        }
        let capital = Self::capital_watch_city(g, pid)?;
        let city = &g.cities[&capital];
        let head = city.queue.first()?;
        if city.hp < 200
            || city.wall_hp <= 0
            || !matches!(head, Item::Wonder { wonder, .. } if *wonder == "statue_of_liberty")
        {
            return None;
        }
        let wonder_turns = g.host_production_turns(capital, head)?;
        let capital_strength = *g.observed_city_strength.get(&capital)?;
        let our_power = *g.observed_military_power.get(&pid)?;
        if !wonder_turns.is_finite()
            || wonder_turns <= REARM_TURNS() + 1.0
            || !capital_strength.is_finite()
            || capital_strength <= 0.0
            || !our_power.is_finite()
            || our_power <= 0.0
        {
            return None;
        }
        let here = city.pos;
        let guard_strength = |kind: Name| {
            let spec = &g.rules.units[kind];
            (spec.class == "military"
                && spec.promotion_class == "anti_cavalry"
                && spec.is_melee_capable()
                && spec.domain.as_deref().is_none_or(|domain| domain == "land"))
            .then_some(spec.strength + ARMOR_MATCHUP())
        };
        let armor_threat = g
            .players
            .iter()
            .filter(|r| {
                r.id != pid
                    && r.alive
                    && r.is_major()
                    && g.has_met(pid, r.id)
                    && !g.same_team(pid, r.id)
                    && !g.is_at_war(pid, r.id)
                    && !g.are_friends(pid, r.id)
                    && !g.are_allied(pid, r.id)
                    && g.peace_treaty_until(pid, r.id).is_none()
                    && g.observed_military_power.get(&r.id).is_some_and(|power| {
                        power.is_finite() && *power >= our_power * ATTACKER_POWER_EDGE()
                    })
            })
            .filter_map(|r| {
                let mut armor = Vec::new();
                let mut guns = Vec::new();
                for unit in g.units.values().filter(|u| {
                    u.owner == r.id
                        && u.hp >= 70
                        && g.host_observed.contains(&u.pos)
                        && g.unit_visible_to(u.id, pid)
                        && g.wdist_capped(here, u.pos, REACH) <= REACH
                        && !g.is_embarked(u)
                }) {
                    let spec = &g.rules.units[unit.kind];
                    if spec
                        .domain
                        .as_deref()
                        .is_some_and(|domain| domain != "land")
                    {
                        continue;
                    }
                    if spec.siege && spec.ranged_attack_strength() >= 65.0 {
                        guns.push(unit.pos);
                    } else if spec.promotion_class == "heavy_cavalry"
                        && spec.is_melee_capable()
                        && spec.strength >= 75.0
                        && spec.strength > capital_strength
                    {
                        armor.push((unit.pos, spec.strength));
                    }
                }
                if armor.is_empty() || guns.is_empty() {
                    return None;
                }
                let dry = Self::native_statue_dry_approach(g, pid, r.id, here);
                if !guns.iter().any(|pos| dry.contains(pos)) {
                    return None;
                }
                armor
                    .into_iter()
                    .filter(|(pos, _)| dry.contains(pos))
                    .map(|(_, strength)| strength)
                    .max_by(f64::total_cmp)
                    .map(|strength| (r.id, strength))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1).then_with(|| b.0.cmp(&a.0)))?;
        let (rival, armor) = armor_threat;
        let enough = |strength| strength >= (armor - COUNTER_STRENGTH_SLACK()).max(capital_strength);
        if g.units.values().any(|u| {
            u.owner == pid
                && u.hp >= 65
                && !g.is_embarked(u)
                && g.wdist_capped(u.pos, here, 2) <= 2
                && guard_strength(u.kind).is_some_and(enough)
        }) {
            return None;
        }
        g.rules
            .units
            .keys()
            .copied()
            .filter_map(|unit| {
                let strength = guard_strength(unit).filter(|strength| enough(*strength))?;
                let item = Item::Unit { unit };
                let turns = g.host_production_turns(capital, &item)?;
                (turns.is_finite()
                    && turns > 0.0
                    && turns <= REARM_TURNS()
                    && g.can_produce(pid, capital, &item))
                .then_some((unit, strength, turns))
            })
            .min_by(|a, b| {
                a.2.total_cmp(&b.2)
                    .then_with(|| b.1.total_cmp(&a.1))
                    .then_with(|| a.0.cmp(&b.0))
            })
            .map(|(unit, _, turns)| (capital, rival, unit, turns))
    }

    /// Do not mistake units across a strait or behind a third major for a
    /// continuous invasion route. A rival city can be a staging endpoint,
    /// but no city may act as a shortcut to another tile.
    fn native_statue_dry_approach(g: &Game, pid: usize, rival: usize, here: Pos) -> BTreeSet<Pos> {
        let mut road = VecDeque::from([(here, 0)]);
        let mut dry = BTreeSet::from([here]);
        while let Some((pos, steps)) = road.pop_front() {
            if steps == MAX_DRY_STEPS {
                continue;
            }
            for next in g.nbrs(pos) {
                if !g.host_observed.contains(&next) || g.unseen_major_borders.contains(&next) {
                    continue;
                }
                let city = g.city_at(next);
                if city.is_some_and(|id| g.cities[&id].owner != rival) {
                    continue;
                }
                // Record rival cities as endpoints, but never walk through them.
                if g.map.get(next).is_some_and(|tile| {
                    g.rules.is_passable(tile)
                        && !g.rules.is_water(tile)
                        && tile.owner_city.is_none_or(|owner| {
                            g.cities
                                .get(&owner)
                                .is_some_and(|city| city.owner == pid || city.owner == rival)
                        })
                }) && dry.insert(next)
                    && city.is_none()
                {
                    road.push_back((next, steps + 1));
                }
            }
        }
        dry
    }
}
