//! Restore a pillaged supply of a fielded army's strategic material before ordinary Builder work.

use super::*;

const REPAIR_DISTANCE: i32 = 4;
const WALK_STEPS: usize = 4;
const WALK_TURNS: u32 = 1;

impl AdvancedAi {
    /// Both repair delegates have already checked the route for danger. When
    /// the Builder cannot pay for the next step today, keep its assignment
    /// and stop the movement loop. Otherwise a lower priority errand can
    /// walk it back out of reach on the same turn. Recheck safety tomorrow.
    fn advance_repair_job(&mut self, g: &mut Game, pid: usize, uid: u32, pos: Pos) -> Option<()> {
        if g.units.get(&uid)?.pos == pos {
            g.apply(pid, &Action::RepairImprovement { unit: uid })
                .ok()?;
            self.builder_targets.remove(&uid);
        } else {
            let step = g.route_step(uid, pos, 0)?;
            if !self.base.waits_for_tomorrow(g, uid, step)
                && !self.base.path_move(g, pid, uid, step)
            {
                return None;
            }
            self.builder_targets.insert(uid, pos);
        }
        Some(())
    }

    fn native_war_has_low_army_supply(g: &Game, pid: usize, resource: Name) -> bool {
        let Some(stock) = g.players[pid].strategic_resources.get(&resource).copied() else {
            return false;
        };
        if !stock.is_finite()
            || stock < 0.0
            || !g
                .observed_strategic_income_adjustments
                .get(&pid)
                .is_some_and(|rates| rates.contains_key(&resource))
            || g.strategic_resource_rate(pid, resource.as_str()) != 0.0
        {
            return false;
        }
        g.units.values().filter(|u| u.owner == pid).any(|unit| {
            let spec = &g.rules.units[unit.kind];
            if spec.class != "military" || !matches!(spec.domain.as_deref(), None | Some("land")) {
                return false;
            }
            // Native unit price is evidence that this supply can still buy
            // a replacement, not a guess that a formerly available unit can
            // still start. The exact Tenochtitlan board held only one such bill
            // at the moment its only connected Iron mine was pillaged.
            if spec.requires_resource == Some(resource) && !g.unit_is_obsolete(pid, unit.kind) {
                let key = Game::production_block_key(&Item::Unit { unit: unit.kind });
                if g.host_unit_resource_prices.iter().any(|(cid, prices)| {
                    g.cities.get(cid).is_some_and(|c| c.owner == pid)
                        && prices.get(&key).is_some_and(|&price| {
                            price.is_finite() && price > 0.0 && stock <= price
                        })
                }) {
                    return true;
                }
                // A depleted stock can remove the unit from all city menus.
                // A fielded unit still paying upkeep, or known to require
                // this material, is enough at literal zero stock.
                if stock == 0.0 && (spec.resource_cost > 0.0 || spec.resource_maintenance > 0.0) {
                    return true;
                }
            }
            // The host may name a live predecessor's bill even when its
            // replacement can't be trained or we have none on the board.
            g.host_unit_facts
                .get(&unit.id)
                .and_then(|facts| facts.upgrade.as_ref())
                .is_some_and(|quote| {
                    quote.to.is_some()
                        && g.map
                            .get(unit.pos)
                            .and_then(|tile| tile.owner_city)
                            .is_some_and(|city| g.cities[&city].owner == pid)
                        && quote.cost.is_some_and(|gold| {
                            gold.is_finite() && gold >= 0.0 && gold <= g.players[pid].gold
                        })
                        && quote.resources.as_ref().is_some_and(|bill| {
                            bill.resource == Some(resource)
                                && bill.cost.is_finite()
                                && bill.cost > 0.0
                                && stock <= bill.cost
                        })
                })
        })
    }

    fn native_war_repair_delegate(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
    ) -> Option<(u32, usize, u32)> {
        let reach = self.barbarian_reach(g, pid, pos, civilian_safety::REACH_SCAN_RADIUS);
        let shown_hostiles: Vec<_> = g
            .units
            .values()
            .filter(|u| {
                u.owner != pid
                    && g.is_at_war(pid, u.owner)
                    && g.host_observed.contains(&u.pos)
                    && g.wdist_capped(u.pos, pos, 8) <= 8
                    && g.rules.units[u.kind].class == "military"
                    && g.rules.units[u.kind].domain.as_deref() != Some("air")
            })
            .map(|u| (u.pos, g.threat_reach(u.id)))
            .collect();
        let safe_land = |uid, tile| {
            g.host_observed.contains(&tile)
                && g.map.get(tile).is_some_and(|t| {
                    !t.flooded
                        && !t.submerged
                        && !g.rules.is_water(t)
                        && t.owner_city
                            .and_then(|cid| g.cities.get(&cid))
                            .is_none_or(|city| city.owner == pid)
                })
                && self.civilian_safe_at(g, pid, uid, tile, &reach)
                && !shown_hostiles.iter().any(|(from, moves)| {
                    g.wdist_capped(*from, tile, 2) <= 2 || moves.contains(&tile)
                })
        };
        g.units
            .values()
            .filter_map(|u| {
                if u.owner != pid
                    || u.kind != "builder"
                    || u.moves_left <= 0.0
                    || u.charges <= 0
                    || u.linked_to.is_some()
                    || self.builder_support.contains_key(&u.id)
                    || g.wdist_capped(u.pos, pos, REPAIR_DISTANCE) > REPAIR_DISTANCE
                    || !safe_land(u.id, u.pos)
                    || !safe_land(u.id, pos)
                {
                    return None;
                }
                if u.pos == pos {
                    return Some((0, 0, u.id));
                }
                let path = g.route_preview(u.id, pos)?;
                let &(end, arrival) = path.last()?;
                (end == pos
                    && arrival <= WALK_TURNS
                    && path.len() <= WALK_STEPS
                    && path.iter().all(|&(step, _)| safe_land(u.id, step)))
                .then_some((arrival, path.len(), u.id))
            })
            .min()
    }

    /// Tenochtitlan t97 had zero Iron flow and only 10 banked, exactly one
    /// host-quoted Man-at-Arms bill. The last-charge Builder two hexes away
    /// instead made another ordinary Mine. Restore the reported land Army
    /// supply with one nearby Builder, without pricing a long or unsafe walk.
    pub(super) fn native_war_strategic_repair_step(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
    ) -> Option<bool> {
        let v = &g.victory_conditions;
        if pid != crate::game::MIRRORED_SEAT
            || g.host_observed.is_empty()
            || g.difficulty != "deity"
            || g.game_speed != crate::setup::GameSpeed::Online
            || g.map_script != crate::setup::MapScript::Pangaea
            || !v.domination
            || !v.score
            || v.science
            || v.culture
            || v.religious
            || v.diplomatic
            || crate::mirror::modeled_major_player_count(g) != 2
            || self.active_victory_target(g) != Some(VictoryTarget::Domination)
            || !g.is_at_war(pid, 1)
        {
            return None;
        }
        let current = g.units.get(&uid)?.pos;
        let (_, _, pos, resource) = g
            .wdisk(current, REPAIR_DISTANCE)
            .into_iter()
            .filter_map(|pos| {
                let tile = g.map.get(pos)?;
                let resource = tile.resource?;
                let improvement = tile.improvement?;
                if !g.host_observed.contains(&pos)
                    || tile.submerged
                    || g.rules.is_water(tile)
                    || g.repairable_improvement_owner(pos) != Some(pid)
                    || g.rules.resources.get(resource)?.class != "strategic"
                    || !Self::improvement_connects(g, improvement.as_str(), resource.as_str())
                    || self.builder_targets.iter().any(|(other, target)| {
                        *other != uid
                            && *target == pos
                            && g.units.get(other).is_some_and(|unit| {
                                unit.owner == pid
                                    && unit.kind == "builder"
                                    && g.wdist_capped(unit.pos, pos, REPAIR_DISTANCE)
                                        <= REPAIR_DISTANCE
                            })
                    })
                    || !Self::native_war_has_low_army_supply(g, pid, resource)
                {
                    return None;
                }
                let (turns, steps, nearest) = self.native_war_repair_delegate(g, pid, pos)?;
                (nearest == uid).then_some((turns, steps, pos, resource))
            })
            .min()?;
        self.advance_repair_job(g, pid, uid, pos)?;
        crate::think!(self.journal(), Expansion, Decision,
            "Builder takes the army's {resource} repair job";
            "the native income is zero, the remaining stock buys at most one quoted replacement and the damaged improvement is safely reachable"; pos);
        Some(true)
    }

    /// Nearest safe Builder within `PLANNING_REPAIR_DISTANCE` tiles and
    /// `PLANNING_REPAIR_TURNS` travel turns for a Fog-of-War clean repair job.
    fn planning_strategic_repair_delegate(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
    ) -> Option<(u32, usize, u32)> {
        const PLANNING_REPAIR_DISTANCE: i32 = 6;
        const PLANNING_REPAIR_STEPS: usize = 8;
        const PLANNING_REPAIR_TURNS: u32 = 3;
        let visible = g.player_vision_frame(pid);
        let reach = self.barbarian_reach(g, pid, pos, civilian_safety::REACH_SCAN_RADIUS);
        let visible_hostiles: Vec<_> = g
            .units
            .values()
            .filter(|u| {
                u.owner != pid
                    && u.hp > 0
                    && g.is_at_war(pid, u.owner)
                    && g.sees(&visible, u.pos)
                    && g.unit_visible_to(u.id, pid)
                    && g.wdist_capped(u.pos, pos, 8) <= 8
                    && g.rules.units[u.kind].class == "military"
                    && g.rules.units[u.kind].domain.as_deref() != Some("air")
            })
            .map(|u| (u.pos, g.threat_reach(u.id)))
            .collect();
        let safe_tile = |uid: u32, tile_pos: Pos| {
            g.map.get(tile_pos).is_some_and(|t| {
                !t.flooded
                    && !t.submerged
                    && t.owner_city
                        .and_then(|cid| g.cities.get(&cid))
                        .is_none_or(|city| city.owner == pid)
            }) && self.civilian_safe_at(g, pid, uid, tile_pos, &reach)
                && !visible_hostiles.iter().any(|(from, moves)| {
                    g.wdist_capped(*from, tile_pos, 2) <= 2 || moves.contains(&tile_pos)
                })
        };
        g.units
            .values()
            .filter_map(|u| {
                if u.owner != pid
                    || u.kind != "builder"
                    || u.moves_left <= 0.0
                    || u.charges <= 0
                    || u.linked_to.is_some()
                    || self.builder_support.contains_key(&u.id)
                    || g.wdist_capped(u.pos, pos, PLANNING_REPAIR_DISTANCE)
                        > PLANNING_REPAIR_DISTANCE
                    || !safe_tile(u.id, u.pos)
                    || !safe_tile(u.id, pos)
                {
                    return None;
                }
                if u.pos == pos {
                    return Some((0, 0, u.id));
                }
                let path = g.route_preview(u.id, pos)?;
                let &(end, arrival) = path.last()?;
                (end == pos
                    && arrival <= PLANNING_REPAIR_TURNS
                    && path.len() <= PLANNING_REPAIR_STEPS
                    && path.iter().all(|&(step, _)| safe_tile(u.id, step)))
                .then_some((arrival, path.len(), u.id))
            })
            .min()
    }

    /// General zero-charge Builder repair of pillaged strategic resource tiles
    /// (Oil, Aluminum, Coal, Niter, Iron, Horses, Uranium) — and pillaged
    /// Luxuries when any city has negative amenities — across all lanes and
    /// map shapes under `plays_planning_rules()`.
    pub(in crate::ai::advanced) fn planning_strategic_repair_step(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
    ) -> Option<bool> {
        if !self.plays_planning_rules() {
            return None;
        }
        let current = g.units.get(&uid)?.pos;
        // Every city's Amenities are worked out only for a Builder with a pillaged Luxury near.
        let amenity_deficit = std::cell::LazyCell::new(|| {
            let _memo = g.query_memo();
            let mut cities = g.player_city_ids(pid).into_iter();
            cities.any(|cid| g.city_amenity_surplus(&g.cities[&cid]) < 0)
        });
        let (_, _, _, pos, resource) = g
            .wdisk(current, 6)
            .into_iter()
            .filter_map(|pos| {
                let tile = g.map.get(pos)?;
                let resource = tile.resource?;
                let improvement = tile.improvement?;
                if tile.flooded
                    || tile.submerged
                    || g.repairable_improvement_owner(pos) != Some(pid)
                    || !Self::improvement_connects(g, improvement.as_str(), resource.as_str())
                {
                    return None;
                }
                let class = g.rules.resources.get(resource)?.class.as_str();
                let priority = match class {
                    "strategic" => 0u8,
                    "luxury" if *amenity_deficit => 1u8,
                    _ => return None,
                };
                if self.builder_targets.iter().any(|(other, target)| {
                    *other != uid
                        && *target == pos
                        && g.units.get(other).is_some_and(|unit| {
                            unit.owner == pid
                                && unit.kind == "builder"
                                && g.wdist_capped(unit.pos, pos, 6) <= 6
                        })
                }) {
                    return None;
                }
                let (turns, steps, nearest) =
                    self.planning_strategic_repair_delegate(g, pid, pos)?;
                (nearest == uid).then_some((priority, turns, steps, pos, resource))
            })
            .min()?;
        self.advance_repair_job(g, pid, uid, pos)?;
        if current == pos {
            crate::think!(self.journal(), Expansion, Decision,
                "Builder repairs pillaged {resource} improvement at zero charge cost";
                "planning-strategic-repair: restores strategic or needed luxury supply before spending Builder charges elsewhere"; pos);
        } else if self.base.is_waiting(g, uid) {
            crate::think!(self.journal(), Expansion, Decision,
                "Builder waits to continue the {resource} repair";
                "the next step costs more Movement than the Builder has left"; pos);
        } else {
            crate::think!(self.journal(), Expansion, Decision,
                "Builder moves toward the pillaged {resource} improvement";
                "the Builder can restore the supply without spending a charge"; pos);
        }
        Some(true)
    }
}

#[cfg(test)]
mod tests;
