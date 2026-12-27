//! `all-lanes-claim-the-colosseum`: bring the Colosseum wonder claim
//! (Entertainment Complex -> Arena -> Colosseum) to multi-player games across
//! all victory lanes, rather than restricting it to 2-major Duels
//! (`duel-grows-first-then-guards`).
//!
//! **Why (Civ VI tournament fundamentals + `duel_grows_first_then_guards.rs`).**
//! - `claim_the_colosseum` proved decisive in Duel screening (`+3.9z` with
//!   `duel-grows-first-then-guards`), yet is gated on `two_major_world(g, pid)`
//!   and therefore never fires in standard 6-player games.
//! - The Colosseum grants `+2 Culture` and `+2 Amenities` to EVERY city center
//!   within 6 tiles. In a 4-to-8 city core empire, covering 3-6 cities adds
//!   +6 to +12 Culture/turn AND +6 to +12 Amenities (+10% to +20% to ALL city
//!   yields via Happy/Ecstatic status) from the Classical/Medieval era onward.
//!
//! **What the gene does.**
//! - Once `games_recreation` is unlocked, the empire has at least 3 cities,
//!   no city is threatened, and no major war opponent outguns us, selects one
//!   quiet city whose Entertainment Complex -> Arena -> Colosseum chain
//!   reaches at least 3 cities (2 if the empire has 3 cities) and completes
//!   within 25 Online-scaled turns (prioritizing any city that already has an
//!   Entertainment Complex or Arena standing!).
//! - Never interrupts a Settler, Walls, Wonder, Spaceport/Space project, or
//!   any item finishing within 2 turns. Stops immediately once the Colosseum
//!   stands anywhere on the map.
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::*;

/// Maximum Online-equivalent turns for all remaining steps (EC + Arena +
/// Colosseum) to complete in the chosen city.
const ALL_LANES_COLOSSEUM_MAX_ONLINE_TURNS: u32 = 25;

/// How far the Colosseum's +2 Culture and +2 Amenities reach.
const ALL_LANES_COLOSSEUM_REACH: i32 = 6;

/// Turns of build time that one extra covered city is worth when comparing
/// candidate Colosseum host cities.
const ALL_LANES_COLOSSEUM_CITY_TURNS: f64 = 4.0;

fn colosseum_scaled_turns(g: &Game, online_turns: u32) -> f64 {
    f64::from(
        online_turns * g.game_speed.cost_percent() / crate::setup::GameSpeed::Online.cost_percent(),
    )
}

impl AdvancedAi {
    fn all_lanes_colosseum_reaches(g: &Game, pos: Pos, centers: &[Pos]) -> usize {
        centers
            .iter()
            .filter(|center| g.wdist(pos, **center) <= ALL_LANES_COLOSSEUM_REACH)
            .count()
    }

    fn all_lanes_colosseum_ground(
        g: &Game,
        cid: u32,
        complex: Pos,
        centers: &[Pos],
    ) -> Option<(usize, Pos)> {
        let home = g.cities[&cid].pos;
        g.map
            .neighbors(complex)
            .into_iter()
            .filter(|pos| {
                *pos != home
                    && g.wdist(*pos, home) <= 3
                    && g.map.get(*pos).is_some_and(|tile| {
                        tile.owner_city == Some(cid)
                            && !tile.hills
                            && tile.resource.is_none()
                            && tile.district.is_none()
                            && tile.wonder.is_none()
                            && g.rules.is_passable(tile)
                            && !g.rules.is_water(tile)
                    })
            })
            .map(|pos| (Self::all_lanes_colosseum_reaches(g, pos, centers), pos))
            .max_by_key(|(reach, pos)| (*reach, std::cmp::Reverse(*pos)))
    }

    fn all_lanes_colosseum_city_quiet(&self, g: &Game, cid: u32) -> bool {
        let hit = g.cities[&cid].last_attacked;
        self.plan.as_ref().and_then(|plan| plan.threatened_city) != Some(cid)
            && !(hit > 0 && g.turn.saturating_sub(hit) <= 4)
    }

    fn all_lanes_colosseum_empire_safe(&self, g: &Game, pid: usize) -> bool {
        if self
            .plan
            .as_ref()
            .is_some_and(|p| p.threatened_city.is_some())
        {
            return false;
        }
        let ours = g.military_power(pid);
        !g.players.iter().any(|other| {
            other.id != pid
                && other.alive
                && other.is_major()
                && g.is_at_war(pid, other.id)
                && g.military_power(other.id) > ours * 0.85
        })
    }

    fn next_all_lanes_colosseum_build(&self, g: &Game, pid: usize) -> Option<(u32, Item, usize)> {
        let complex = crate::name!("entertainment_complex");
        let colosseum = crate::name!("colosseum");
        let arena = Item::Building {
            building: crate::name!("arena"),
        };
        let cities = g.player_city_ids(pid);
        if cities.len() < 3 {
            return None;
        }
        let min_reach = if cities.len() >= 4 { 3 } else { 2 };
        let centers: Vec<Pos> = cities.iter().map(|cid| g.cities[cid].pos).collect();
        let max_turns = colosseum_scaled_turns(g, ALL_LANES_COLOSSEUM_MAX_ONLINE_TURNS);

        // If any quiet city already holds an Entertainment Complex (standing or
        // queued) with valid Colosseum ground reaching >= min_reach, finish the
        // Arena -> Colosseum chain there first!
        let begun = cities
            .iter()
            .filter(|cid| self.all_lanes_colosseum_city_quiet(g, **cid))
            .filter_map(|&cid| {
                let city = &g.cities[&cid];
                let stands = g.city_district_family_position(city, complex);
                let starts = matches!(city.queue.first(), Some(Item::District { district, .. })
                    if g.district_family(*district) == complex);
                if stands.is_none() && !starts {
                    return None;
                }
                let wonder = g
                    .wonder_sites(cid, colosseum.as_str())
                    .into_iter()
                    .map(|pos| (Self::all_lanes_colosseum_reaches(g, pos, &centers), pos))
                    .max_by_key(|(reach, pos)| (*reach, std::cmp::Reverse(*pos)));
                let (reach, next_item, rem_cost) = if let Some((reach, pos)) = wonder {
                    let w = Item::Wonder {
                        wonder: colosseum,
                        pos,
                    };
                    if g.can_produce(pid, cid, &w) {
                        let c = (g.item_cost_for_city(pid, cid, &w)
                            - g.item_invested_production(cid, &w))
                        .max(0.0);
                        (reach, w, c)
                    } else if g.can_produce(pid, cid, &arena) {
                        let c = (g.item_cost_for_city(pid, cid, &arena)
                            - g.item_invested_production(cid, &arena))
                        .max(0.0)
                            + g.item_cost_for_city(pid, cid, &w);
                        (reach, arena.clone(), c)
                    } else {
                        return None;
                    }
                } else if let Some(by) = stands {
                    let (reach, ground) = Self::all_lanes_colosseum_ground(g, cid, by, &centers)?;
                    if !g.can_produce(pid, cid, &arena) {
                        return None;
                    }
                    let w = Item::Wonder {
                        wonder: colosseum,
                        pos: ground,
                    };
                    let c = (g.item_cost_for_city(pid, cid, &arena)
                        - g.item_invested_production(cid, &arena))
                    .max(0.0)
                        + g.item_cost_for_city(pid, cid, &w);
                    (reach, arena.clone(), c)
                } else {
                    return None;
                };
                if reach < min_reach {
                    return None;
                }
                let turns = rem_cost / g.city_yields(cid).production.max(0.5);
                (turns <= max_turns).then_some((
                    reach as f64 * ALL_LANES_COLOSSEUM_CITY_TURNS - turns,
                    cid,
                    next_item,
                    reach,
                ))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
        if let Some((_, cid, item, reach)) = begun {
            return Some((cid, item, reach));
        }

        // Otherwise start an Entertainment Complex in the quiet city whose
        // Colosseum reaches the most of our cities and completes within budget.
        cities
            .iter()
            .filter(|cid| self.all_lanes_colosseum_city_quiet(g, **cid))
            .flat_map(|cid| {
                g.producible_items(pid, *cid)
                    .into_iter()
                    .map(move |item| (*cid, item))
            })
            .filter_map(|(cid, item)| {
                let Item::District { district, pos } = &item else {
                    return None;
                };
                if g.district_family(*district) != complex {
                    return None;
                }
                let (reach, ground) = Self::all_lanes_colosseum_ground(g, cid, *pos, &centers)?;
                if reach < min_reach {
                    return None;
                }
                let wonder = Item::Wonder {
                    wonder: colosseum,
                    pos: ground,
                };
                let cost: f64 = [&item, &arena, &wonder]
                    .into_iter()
                    .map(|step| g.item_cost_for_city(pid, cid, step))
                    .sum();
                let turns = cost / g.city_yields(cid).production.max(0.5);
                (turns <= max_turns).then_some((
                    reach as f64 * ALL_LANES_COLOSSEUM_CITY_TURNS - turns,
                    cid,
                    item,
                    reach,
                ))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)))
            .map(|(_, cid, item, reach)| (cid, item, reach))
    }

    /// Claim the Entertainment Complex -> Arena -> Colosseum chain in one quiet
    /// core city when `all-lanes-claim-the-colosseum` is enabled. Exact no-op
    /// with the gene off.
    pub(super) fn claim_all_lanes_colosseum(&self, g: &mut Game, pid: usize) {
        if !self.all_lanes_claim_the_colosseum
            || self.base.minor
            || self.base.barb
            || !g.players[pid]
                .civics
                .contains(&crate::name!("games_recreation"))
            || g.map
                .tiles
                .values()
                .any(|tile| tile.wonder == Some(crate::name!("colosseum")))
            || !self.all_lanes_colosseum_empire_safe(g, pid)
        {
            return;
        }
        let Some((city, item, reach)) = self.next_all_lanes_colosseum_build(g, pid) else {
            return;
        };
        let head = g.cities[&city].queue.first();
        let keep_head = head.is_some_and(|head| {
            let left = (g.item_cost_for_city(pid, city, head) - g.cities[&city].production).max(0.0);
            *head == item
                || matches!(head, Item::Unit { unit } if *unit == "settler")
                || matches!(head, Item::Building { building } if g.rules.is_wall(*building))
                || matches!(head, Item::Wonder { .. })
                || matches!(head, Item::District { district, .. } if g.district_family(*district) == crate::name!("spaceport"))
                || matches!(head, Item::Project { project } if g.rules.projects.get(project).is_some_and(|p| p.district == Some(crate::name!("spaceport"))))
                || left / g.city_yields(city).production.max(0.5) <= 2.0
        });
        if keep_head {
            return;
        }
        let displaced = head.map_or_else(|| "nothing".to_string(), Self::plain_item);
        let name = Self::plain_item(&item);
        if g.apply(pid, &Action::Produce { city, item }).is_ok() {
            think!(self.journal(), Economy, Decision,
                "{} starts {name} toward the Colosseum (reaches {reach} cities)",
                g.cities[&city].name;
                "all-lanes-claim-the-colosseum: goes ahead of {displaced}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn four_city_ffa_board() -> (Game, u32) {
        let mut g = Game::new_full(6, 44, 28, 73_901, 250, 0, false);
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
        }
        let c0 = g.found_city_for(0, crate::hex::offset_to_axial(10, 10), None);
        let _c1 = g.found_city_for(0, crate::hex::offset_to_axial(14, 10), None);
        let _c2 = g.found_city_for(0, crate::hex::offset_to_axial(10, 14), None);
        let _c3 = g.found_city_for(0, crate::hex::offset_to_axial(14, 14), None);
        for cid in g.player_city_ids(0) {
            g.cities.get_mut(&cid).unwrap().pop = 7;
        }
        // Give city c0 strong production via mines on ring-2 hills far from flat
        // EC/Colosseum ground.
        for (dx, dy) in [(-2, 0), (-2, 1), (-2, -1), (0, -2)] {
            let p = crate::hex::offset_to_axial(10 + dx, 10 + dy);
            if let Some(tile) = g.map.tiles.get_mut(&p) {
                tile.hills = true;
                tile.improvement = Some(crate::name!("mine"));
                tile.owner_city = Some(c0);
                let owned = &mut g.cities.get_mut(&c0).unwrap().owned_tiles;
                if !owned.contains(&p) {
                    owned.push(p);
                }
            }
        }
        g.players[0].civics.insert(crate::name!("code_of_laws"));
        g.players[0].civics.insert(crate::name!("craftsmanship"));
        g.players[0].civics.insert(crate::name!("early_empire"));
        g.players[0].civics.insert(crate::name!("games_recreation"));
        g.turn = 65;
        g.board_written();
        (g, c0)
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().all_lanes_claim_the_colosseum);
        assert!(!AdvancedAi::legacy().all_lanes_claim_the_colosseum);
        let mut ai = AdvancedAi::new();
        ai.enable_all_lanes_claim_the_colosseum();
        assert!(ai.all_lanes_claim_the_colosseum);
        ai.disable_all_lanes_claim_the_colosseum();
        assert!(!ai.all_lanes_claim_the_colosseum);
    }

    /// On a 6-player FFA board with 4 clustered cities, duel-only
    /// `claim_the_colosseum` does nothing while `all-lanes-claim-the-colosseum`
    /// starts the Entertainment Complex -> Arena -> Colosseum chain!
    #[test]
    fn six_player_empire_claims_colosseum_chain_covering_three_cities() {
        let (mut off_g, _) = four_city_ffa_board();
        let mut on_g = off_g.clone();

        let mut off_ai = AdvancedAi::targeting(VictoryTarget::Science);
        off_ai.enable_duel_grows_first_then_guards();
        off_ai.claim_the_colosseum(&mut off_g, 0);
        off_ai.claim_all_lanes_colosseum(&mut off_g, 0);
        assert!(
            off_g
                .player_city_ids(0)
                .iter()
                .all(|cid| off_g.cities[cid].queue.is_empty()),
            "off: duel-only claim does not fire in 6-player games"
        );

        let mut on_ai = AdvancedAi::targeting(VictoryTarget::Science);
        on_ai.enable_all_lanes_claim_the_colosseum();
        on_ai.claim_all_lanes_colosseum(&mut on_g, 0);
        let queued_ec = on_g.player_city_ids(0).into_iter().find(|cid| {
            matches!(
                on_g.cities[cid].queue.first(),
                Some(Item::District { district, .. })
                    if on_g.district_family(*district) == crate::name!("entertainment_complex")
            )
        });
        assert!(
            queued_ec.is_some(),
            "on: starts Entertainment Complex toward Colosseum in 6-player FFA"
        );
    }

    #[test]
    fn skips_when_colosseum_already_stands_or_threatened() {
        let (mut g, c0) = four_city_ffa_board();
        let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
        ai.enable_all_lanes_claim_the_colosseum();
        ai.plan = Some(StrategicPlan {
            strategy: GrandStrategy::Culture,
            target_player: None,
            target_city: None,
            threatened_city: Some(c0),
            desired_cities: 6,
            assessed_turn: g.turn,
        });
        ai.claim_all_lanes_colosseum(&mut g, 0);
        assert!(
            g.player_city_ids(0)
                .iter()
                .all(|cid| g.cities[cid].queue.is_empty()),
            "threatened empire skips Colosseum"
        );

        ai.plan = None;
        let far = crate::hex::offset_to_axial(30, 20);
        g.map.tiles.get_mut(&far).unwrap().wonder = Some(crate::name!("colosseum"));
        ai.claim_all_lanes_colosseum(&mut g, 0);
        assert!(
            g.player_city_ids(0)
                .iter()
                .all(|cid| g.cities[cid].queue.is_empty()),
            "already-built Colosseum stops the claim"
        );
    }
}
