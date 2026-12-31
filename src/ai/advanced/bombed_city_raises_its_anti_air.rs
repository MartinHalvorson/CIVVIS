//! `bombed-city-raises-its-anti-air`: a city a hostile bomber can reach, and
//! our original capital through any war with a major, keeps one ground
//! anti-air unit (Anti-Air Gun, Mobile SAM) in range of its City Center.
//!
//! **Why (live T11, 2026-12-04/05).** In 23 T11 games an enemy Bomber or Jet
//! Bomber struck one of our cities; 13 of them ended in the rival's Conquest
//! win. In 22 of the 23 we never fielded an interceptor: no Fighter, no
//! Anti-Air Gun, one Mobile SAM in one game. 4 of about 170 bomber strikes
//! took any damage. The ground anti-air was usually on the struck city's
//! build list (Anti-Air Gun 227 Production, Mobile SAM 295, neither needs a
//! strategic resource).
//! - `civvis-t11-20261205T192041Z` (duel, Khmer against Sweden). At war
//!   from turn 147, with 16 cities to Sweden's 5 and 1.4 times its power.
//!   One Jet Bomber, based at an aerodrome beside Sweden's city at civ6
//!   (19, 12), struck Angkor Thom from turn 171 to 176 for 10, 21, 33, 44,
//!   then 65 and 79, and took no damage. 253 of the 259 points of city and
//!   wall damage were the bomber's. A land unit walked in at turn 177: in a
//!   two-player game the original capital is the Conquest loss. A Mobile SAM
//!   was on Angkor Thom's list at 8 turns from turn 168. The city's queue went
//!   to Rocket Artillery and then a Modern Armor ("under fire or facing a
//!   confirmed siege"), which cannot touch an aircraft.
//! - Bombers are rarely seen before they strike. They wait at aerodromes
//!   beyond our vision: in 12 of these games the first rival bomber on our
//!   board was seen on or after its first strike. So a rule that waits for a
//!   sighting starts a 5 to 30 turn build too late for the capital, and the
//!   capital is covered from the outbreak of the war instead.
//! - The existing native (`native_capital_air_cover`) covers only a Deity
//!   Pangaea Domination duel, and only when two rival bombers are seen in
//!   reach, the capital's queue is empty, no defence claim holds it and the
//!   build is 6 turns or fewer. None of that held in `192041Z`.
//!
//! **What the gene does.** A *covered city* is our original capital while we
//! are at war with a major, or any city of ours a hostile bomber we can see
//! reaches from its base (its attack range from its air base). Such a city is
//! *uncovered* while no ground anti-air unit of ours (Anti-Air Strength 90 or
//! more, at least half health) stands within its anti-air range of the City
//! Center and no Fighter of ours patrols within one tile of it.
//! - **The claim** (`claim_bombed_city_anti_air`, early in
//!   `run_idle_queue_claims`). One uncovered city a turn starts the strongest
//!   ground anti-air unit it can build without a strategic resource: within
//!   [`ANTI_AIR_REACHED_TURNS`] for a city a bomber reaches, or
//!   [`ANTI_AIR_CAPITAL_TURNS`] for the capital before any bomber is seen. A
//!   reached city goes first, the most damaged of them first. It keeps its
//!   queue for walls or a repair, a land soldier in a city the plan names as
//!   threatened, anything done this turn, and anything over half paid.
//! - **The siege switch** (`redirect_unsafe_city_queue_for_defense`). In a
//!   city a hostile bomber reaches, the anti-air unit is the defence it picks
//!   while the city is uncovered, and an anti-air head is kept, so the
//!   confirmed-defence reapply does not put a tank back over it.
//! - **The governor** keeps a claimed anti-air head while its city is still
//!   covered and uncovered, and `upkeep-waits-for-the-income` does not set it
//!   aside (the native capital air cover has the same waiver). On replayed
//!   boards that gene set the unit aside at once and the governor refilled
//!   the queue with a Machine Gun or an AT Crew.
//! - **The post.** The anti-air unit covering a covered city is held there:
//!   it is not linked to a soldier (a linked support unit leaves with it) and
//!   is hidden from the turn's unit assignments.
//!
//! Off, nothing changes. Grep the journal for
//! `bombed-city-raises-its-anti-air:`.

use super::*;

/// The slowest anti-air unit started for a city a hostile bomber reaches,
/// in turns at its Production. `192041Z`'s Angkor Thom quoted 8 for a Mobile
/// SAM; its siege lasted 6.
pub(super) const ANTI_AIR_REACHED_TURNS: f64 = 10.0;

/// The slowest anti-air unit started for the original capital before a
/// bomber is seen. Wider: the war's bombers arrive tens of turns after it
/// opens (the 12 games: 7 to 130 turns from the declaration to the first
/// strike).
pub(super) const ANTI_AIR_CAPITAL_TURNS: f64 = 15.0;

/// The weakest ground unit that counts as anti-air cover: the Anti-Air Gun.
pub(super) const ANTI_AIR_MIN_STRENGTH: f64 = 90.0;

/// The claim's best candidate so far: its rank (not reached, minus its
/// damage, city id), the unit, its build turns, and whether a bomber reaches
/// the city.
type AntiAirPick = ((bool, i32, u32), Item, f64, bool);

/// A ground anti-air unit: not aircraft or ship, with Anti-Air Strength.
fn ground_anti_air(spec: &crate::rules::UnitSpec) -> bool {
    !matches!(spec.domain.as_deref(), Some("air" | "sea"))
        && spec.anti_air_strength >= ANTI_AIR_MIN_STRENGTH
}

/// An item the claim may build: a support anti-air unit that needs no
/// strategic resource.
pub(super) fn anti_air_item(g: &Game, item: &Item) -> bool {
    matches!(item, Item::Unit { unit } if g.rules.units.get(unit).is_some_and(|spec| {
        spec.class == "support" && ground_anti_air(spec) && spec.requires_resource.is_none()
    }))
}

impl AdvancedAi {
    /// Whether any war enemy of `pid` currently fields a Bomber detected by `pid`.
    fn hostile_enemy_fields_bombers(g: &Game, pid: usize) -> bool {
        if g.war_mask_cached(pid) == Some(0) {
            return false;
        }
        g.units.values().any(|unit| {
            unit.owner != pid
                && unit.hp > 0
                && g.is_at_war(pid, unit.owner)
                && g.rules.units[unit.kind].promotion_class == "air_bomber"
                && g.unit_detected_by(unit, pid)
        })
    }

    /// Whether `city` stands an unpillaged Spaceport district.
    fn city_has_active_spaceport(g: &Game, city: &crate::game::City) -> bool {
        city.districts.iter().any(|(district, pos)| {
            g.district_family(*district) == "spaceport"
                && g.map.get(*pos).is_some_and(|tile| !tile.pillaged)
        })
    }

    /// Whether a hostile bomber we can see reaches `pos` from its air base.
    pub(super) fn hostile_bomber_reaches(g: &Game, pid: usize, pos: Pos) -> bool {
        if g.war_mask_cached(pid) == Some(0) {
            return false;
        }
        g.units.values().any(|unit| {
            if unit.owner == pid
                || unit.hp <= 0
                || !g.is_at_war(pid, unit.owner)
                || g.rules.units[unit.kind].promotion_class != "air_bomber"
                || !g.unit_detected_by(unit, pid)
            {
                return false;
            }
            let range = g.unit_attack_range(unit.id);
            g.wdist_capped(g.air_operation_origin(unit.id), pos, range) <= range
        })
    }

    /// Our unit giving `cid` anti-air cover: a ground anti-air unit at half
    /// health or more within its anti-air range of the City Center, or a
    /// Fighter patrolling within one tile of it. Ground first.
    pub(super) fn anti_air_cover(g: &Game, pid: usize, cid: u32) -> Option<u32> {
        let center = g.cities.get(&cid)?.pos;
        let ground = g
            .units
            .values()
            .filter(|unit| {
                let spec = &g.rules.units[unit.kind];
                unit.owner == pid
                    && unit.hp >= 50
                    && ground_anti_air(spec)
                    && !g.is_embarked(unit)
                    && g.wdist(unit.pos, center) <= spec.anti_air_range.max(1)
            })
            .map(|unit| (g.wdist(unit.pos, center), unit.id))
            .min()
            .map(|(_, id)| id);
        ground.or_else(|| {
            g.units
                .values()
                .find(|unit| {
                    unit.owner == pid
                        && unit.hp >= 50
                        && g.rules.units[unit.kind].promotion_class == "air_fighter"
                        && unit.air_patrol
                        && unit
                            .air_patrol_pos
                            .is_some_and(|patrol| g.wdist(patrol, center) <= 1)
                })
                .map(|unit| unit.id)
        })
    }

    /// Whether `cid` is a covered city (see the module), and whether a
    /// hostile bomber reaches it. `None` with the gene off or for a city that
    /// is neither.
    pub(super) fn bombed_city_covered(&self, g: &Game, pid: usize, cid: u32) -> Option<bool> {
        let explicit = self.bombed_city_raises_its_anti_air;
        let auto_armed = !explicit && self.large_no_barbarians_planning_game(g);
        if !explicit && !auto_armed {
            return None;
        }
        let city = g.cities.get(&cid)?;
        if city.owner != pid {
            return None;
        }
        let reached = Self::hostile_bomber_reaches(g, pid, city.pos);
        let capital = city.is_capital && city.original_owner == pid;
        let air_war_pad_or_capital = self.plays_planning_rules()
            && Self::hostile_enemy_fields_bombers(g, pid)
            && (Self::city_has_active_spaceport(g, city) || (auto_armed && capital));
        if auto_armed {
            // Auto-arming the blind wartime-capital clause without a hostile
            // bomber on the board diverted Spaceport capitals into preventive
            // Anti-Air Guns during non-air wars. Cover reached cities, plus
            // active Spaceports and our original capital once a war enemy is
            // actually detected fielding bombers.
            return (reached || air_war_pad_or_capital).then_some(reached);
        }
        (reached || air_war_pad_or_capital || (capital && g.at_war_with_a_major(pid)))
            .then_some(reached)
    }

    /// The anti-air unit `cid` would start and its build turns: the
    /// strongest it can build, then the quickest, within the module's turn
    /// bars and before the game ends. `None` with the gene off, for a city
    /// that is not covered, or one already covered by a unit of ours.
    pub(super) fn bombed_city_anti_air_item(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
    ) -> Option<(Item, f64)> {
        let reached = self.bombed_city_covered(g, pid, cid)?;
        if Self::anti_air_cover(g, pid, cid).is_some() {
            return None;
        }
        let max_turns = if reached {
            ANTI_AIR_REACHED_TURNS
        } else {
            ANTI_AIR_CAPITAL_TURNS
        };
        let left = g
            .turn_limit()
            .map_or(f64::INFINITY, |limit| limit.saturating_sub(g.turn) as f64);
        if g.is_arena() && g.tactics.production == 0 {
            return None;
        }
        let mut production: Option<f64> = None;
        g.rules
            .units
            .iter()
            .filter(|(_, spec)| {
                spec.class == "support" && ground_anti_air(spec) && spec.requires_resource.is_none()
            })
            .filter_map(|(&unit, spec)| {
                let item = Item::Unit { unit };
                if !g.can_produce(pid, cid, &item) {
                    return None;
                }
                let turns = g.host_production_turns(cid, &item).unwrap_or_else(|| {
                    let prod =
                        *production.get_or_insert_with(|| g.city_yields(cid).production.max(0.5));
                    g.item_remaining_cost_for_city(pid, cid, &item) / prod
                });
                let strength = spec.anti_air_strength;
                (turns > 0.0 && turns <= max_turns && turns + 1.0 < left)
                    .then_some((item, turns, strength))
            })
            .max_by(|a, b| {
                a.2.total_cmp(&b.2)
                    .then_with(|| b.1.total_cmp(&a.1))
                    .then_with(|| format!("{:?}", b.0).cmp(&format!("{:?}", a.0)))
            })
            .map(|(item, turns, _)| (item, turns))
    }

    /// Whether `item` at the head of `cid` is an anti-air unit the gene keeps:
    /// the city is still covered and uncovered, and the unit still legal.
    pub(super) fn bombed_city_anti_air_holds(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        item: &Item,
    ) -> bool {
        anti_air_item(g, item)
            && g.cities.get(&cid).and_then(|city| city.queue.first()) == Some(item)
            && self.bombed_city_covered(g, pid, cid).is_some()
            && Self::anti_air_cover(g, pid, cid).is_none()
            && g.can_produce(pid, cid, item)
    }

    /// The siege switch's defence for `cid`: its anti-air unit while a hostile
    /// bomber reaches it and nothing of ours covers it. `None` with the gene
    /// off and otherwise.
    pub(super) fn bombed_city_anti_air_defence(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
    ) -> Option<Item> {
        if self.bombed_city_covered(g, pid, cid) != Some(true) {
            return None;
        }
        self.bombed_city_anti_air_item(g, pid, cid)
            .map(|(item, _)| item)
    }

    /// Whether the claim may take the place of `head` in `cid`: not walls or
    /// a repair, not a land soldier in the city the plan names as threatened,
    /// not an authoritative Science endgame launch/laser project unless a
    /// hostile bomber actually reaches the city, nothing done this turn, and
    /// nothing over half paid.
    fn bombed_city_may_displace(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        head: &Item,
        plan: &StrategicPlan,
        reached: bool,
    ) -> bool {
        if anti_air_item(g, head) {
            return false;
        }
        if !reached && self.science_endgame_queue_authoritative(g, pid, cid, head) {
            return false;
        }
        let cost = g.item_cost_for_city(pid, cid, head);
        let invested = g.item_invested_production(cid, head);
        if cost - invested <= g.city_yields(cid).production || invested > 0.5 * cost {
            return false;
        }
        match head {
            Item::Unit { .. } | Item::Formation { .. } => {
                plan.threatened_city != Some(cid) || !Self::active_queue_is_defensive(g, head)
            }
            _ => !Self::active_queue_is_defensive(g, head),
        }
    }

    /// See the module: one uncovered city a turn starts its anti-air unit,
    /// the cities a bomber reaches first (the most damaged first), then the
    /// capital. Exact no-op with the gene off.
    pub(super) fn claim_bombed_city_anti_air(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !(self.bombed_city_raises_its_anti_air || self.large_no_barbarians_planning_game(g)) {
            return;
        }
        let mut best: Option<AntiAirPick> = None;
        for cid in g.player_city_ids(pid) {
            let Some(reached) = self.bombed_city_covered(g, pid, cid) else {
                continue;
            };
            let Some((item, turns)) = self.bombed_city_anti_air_item(g, pid, cid) else {
                continue;
            };
            if let Some(head) = g.cities[&cid].queue.first() {
                if !self.bombed_city_may_displace(g, pid, cid, head, plan, reached) {
                    continue;
                }
            }
            let city = &g.cities[&cid];
            let damage = CITY_MAX_HP.saturating_sub(city.hp)
                + g.city_max_wall_hp(city).saturating_sub(city.wall_hp);
            let rank = (!reached, -damage, cid);
            if best.as_ref().is_none_or(|(old, ..)| rank < *old) {
                best = Some((rank, item, turns, reached));
            }
        }
        let Some(((_, _, cid), item, turns, reached)) = best else {
            return;
        };
        let head = g.cities[&cid].queue.first().cloned();
        let name = g.cities[&cid].name.clone();
        let label = Self::plain_item(&item);
        if g.apply(
            pid,
            &Action::Produce {
                city: cid,
                item: item.clone(),
            },
        )
        .is_ok()
        {
            let why = if reached {
                "a hostile bomber we can see reaches it"
            } else if Self::city_has_active_spaceport(g, &g.cities[&cid])
                && !(g.cities[&cid].is_capital && g.cities[&cid].original_owner == pid)
            {
                "our active Spaceport city, at war with a bomber power"
            } else {
                "our original capital, at war with a major"
            };
            think!(self.journal(), Military, Decision,
                "{name} starts the {label} against the bombers";
                "bombed-city-raises-its-anti-air: {why}, and no anti-air of ours covers it; \
                 {turns:.0} turns{}",
                head.map_or(String::new(), |item| format!(
                    "; {} keeps its progress", Self::plain_item(&item))));
        }
    }

    /// The anti-air units holding a covered city's cover, one a city, that
    /// the turn's unit assignments and formation links leave in place. Empty
    /// with the gene off.
    pub(super) fn bombed_city_anti_air_posts(&self, g: &Game, pid: usize) -> Vec<u32> {
        if !(self.bombed_city_raises_its_anti_air || self.large_no_barbarians_planning_game(g)) {
            return Vec::new();
        }
        g.player_city_ids(pid)
            .into_iter()
            .filter(|cid| self.bombed_city_covered(g, pid, *cid).is_some())
            .filter_map(|cid| Self::anti_air_cover(g, pid, cid))
            .filter(|uid| {
                g.units.get(uid).is_some_and(|unit| {
                    g.rules.units[unit.kind].class == "support" && unit.linked_to.is_none()
                })
            })
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }
}

#[cfg(test)]
mod tests;
