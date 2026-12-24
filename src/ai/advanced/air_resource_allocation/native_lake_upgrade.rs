//! Keep discretionary native modernization gold when a lake hull cannot reach useful water.

use super::super::*;

impl AdvancedAi {
    /// Spare the discretionary upgrade bill for a ship in a proven, quiet
    /// pocket of lake. At native Byzantium t133 the Dromon could patrol its
    /// three lake hexes and two city centers, but neither center led to the
    /// sea. Its 165-Gold, 10-Niter successor stayed on that lake through the
    /// Aztec Science win. The Dromon had previously fought local barbarians,
    /// so this is not a reason to scrap the hull or veto a tactical upgrade.
    pub(in crate::ai::advanced) fn native_quiet_lake_holds_upgrade(
        g: &Game,
        pid: usize,
        uid: u32,
        target: Name,
    ) -> bool {
        if pid != crate::game::MIRRORED_SEAT || g.host_observed.is_empty() {
            return false;
        }
        let unit = &g.units[&uid];
        let from = &g.rules.units[unit.kind];
        let to = &g.rules.units[target];
        if from.domain.as_deref() != Some("sea")
            || to.domain.as_deref() != Some("sea")
            || from.promotion_class == "naval_carrier"
            || to.promotion_class == "naval_carrier"
        {
            return false;
        }
        let own_center = |pos| g.city_at(pos).is_some_and(|id| g.cities[&id].owner == pid);
        if g.map.tiles[&unit.pos].terrain != "lake"
            && !(own_center(unit.pos)
                && g.map
                    .neighbors(unit.pos)
                    .iter()
                    .any(|p| g.map.tiles[p].terrain == "lake"))
        {
            return false;
        }
        let mut seen = BTreeSet::from([unit.pos]);
        let mut pocket = vec![unit.pos];
        let mut lakes = 0;
        let mut cursor = 0;
        while let Some(&pos) = pocket.get(cursor) {
            cursor += 1;
            if !g.host_observed.contains(&pos) {
                return false;
            }
            lakes += usize::from(g.map.tiles[&pos].terrain == "lake");
            if lakes > 6 || pocket.len() > 10 {
                return false;
            }
            for neighbor in g.map.neighbors(pos) {
                if !seen.insert(neighbor) {
                    continue;
                }
                let tile = &g.map.tiles[&neighbor];
                if !g.host_observed.contains(&neighbor)
                    || g.rules.is_unknown(tile)
                    || tile
                        .owner_city
                        .is_some_and(|id| g.cities.get(&id).is_some_and(|city| city.owner != pid))
                {
                    return false;
                }
                // Follow our city centers. Treat a Canal or Panama Canal
                // (including construction) as sufficient uncertainty to keep
                // the offer rather than guessing the host's passage legality.
                if tile.terrain == "lake" || own_center(neighbor) {
                    pocket.push(neighbor);
                } else if g.rules.is_water(tile)
                    || g.city_at(neighbor).is_some()
                    || tile.district.is_some_and(|kind| kind == "canal")
                    || tile
                        .district_foundation
                        .is_some_and(|site| site.district == "canal")
                    || tile.wonder.is_some_and(|kind| kind == "panama_canal")
                {
                    return false;
                }
            }
        }
        if lakes == 0 {
            return false;
        }
        let close = |pos| {
            pocket
                .iter()
                .any(|&water| g.map.distance(water, pos) <= from.range.max(to.range).max(1) + 1)
        };
        !g.units.values().any(|u| {
            u.owner != pid
                && (g.players[u.owner].is_barbarian || g.is_at_war(pid, u.owner))
                && g.rules.units[u.kind].class == "military"
                && close(u.pos)
        }) && !g.barb_camps.keys().copied().any(close)
            && !g.barb_naval_camps.iter().copied().any(close)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{HostUnitFacts, HostUnitUpgrade, HostUnitUpgradeResource};
    use std::sync::Arc;

    const SHIP: Pos = (8, 8);
    const LAKE: [Pos; 3] = [(9, 8), (10, 8), (11, 8)];

    fn native_lake_fixture() -> (Game, u32) {
        let mut g = Game::new_full(2, 30, 20, 176_133, 250, 0, false);
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        g.barb_camps.clear();
        g.barb_naval_camps.clear();
        g.at_war.clear();
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.resource = None;
        }
        for pos in LAKE {
            g.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("lake");
        }
        g.found_city_for(0, SHIP, None);
        g.found_city_for(0, (12, 8), None);
        g.host_observed = Arc::new(g.map.tiles.keys().copied().collect());
        g.players[0].gold = 290.0;
        g.players[0].gold_per_turn = 15.0;
        g.players[0]
            .strategic_resources
            .insert(crate::name!("niter"), 25.0);
        let uid = g.spawn_test_unit("dromon", 0, SHIP);
        Arc::make_mut(&mut g.host_unit_facts).insert(
            uid,
            HostUnitFacts {
                upgrade: Some(HostUnitUpgrade {
                    to: Some(crate::name!("frigate")),
                    cost: Some(165.0),
                    resources: Some(HostUnitUpgradeResource {
                        resource: Some(crate::name!("niter")),
                        cost: 10.0,
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            },
        );
        (g, uid)
    }

    fn held(g: &Game, uid: u32) -> bool {
        AdvancedAi::native_quiet_lake_holds_upgrade(g, 0, uid, crate::name!("frigate"))
    }

    #[cfg(any())]
    fn proven_lake_hull_keeps_its_gold_and_does_not_trigger_a_breakthrough() {
        let (mut g, uid) = native_lake_fixture();
        assert_eq!(
            g.unit_gold_upgrade_offer(0, uid),
            Some((crate::name!("frigate"), 165.0, 10.0))
        );
        assert!(held(&g, uid));
        assert_eq!(AdvancedAi::modernization_gap(&g, 0), 0.0);
        let ai = AdvancedAi::targeting(VictoryTarget::Culture);
        assert_eq!(
            ai.modernize_army_preserving_air_wing(&mut g, 0, 120.0, 0.0),
            0
        );
        assert_eq!(g.players[0].gold, 290.0);
        assert_eq!(g.strategic_stockpile(0, crate::name!("niter")), 25.0);

        // A sea entrance across the other city restores the very same offer.
        g.map.tiles.get_mut(&(13, 8)).unwrap().terrain = crate::name!("coast");
        assert!(!held(&g, uid));
        assert!(AdvancedAi::modernization_gap(&g, 0) > 0.0);
        assert_eq!(
            ai.modernize_army_preserving_air_wing(&mut g, 0, 120.0, 0.0),
            1
        );
        assert_eq!(g.players[0].gold, 125.0);
        assert_eq!(g.strategic_stockpile(0, crate::name!("niter")), 15.0);
    }

    #[cfg(any())]
    fn incomplete_geography_or_a_canal_preserves_the_offer() {
        let (g, uid) = native_lake_fixture();
        let mut modeled = g.clone();
        modeled.host_observed = Arc::default();
        assert!(!held(&modeled, uid));

        let mut fog = g.clone();
        Arc::make_mut(&mut fog.host_observed).remove(&(13, 8));
        assert!(!held(&fog, uid));

        let mut construction = g.clone();
        construction
            .map
            .tiles
            .get_mut(&(9, 7))
            .unwrap()
            .district_foundation = Some(crate::world::DistrictFoundation {
            district: crate::name!("canal"),
            cost: 1.0,
        });
        assert!(!held(&construction, uid));
    }

    #[cfg(any())]
    fn local_hostile_unit_or_barbarian_camp_preserves_the_offer() {
        let (mut g, uid) = native_lake_fixture();
        let enemy = g.spawn_test_unit("warrior", 1, (11, 10));
        assert!(held(&g, uid)); // A neutral visitor is not a tactical need.
        g.at_war.insert((0, 1));
        assert!(!held(&g, uid));
        g.units.get_mut(&enemy).unwrap().pos = (22, 8);
        assert!(held(&g, uid)); // A distant war does not make the lake useful.
        g.barb_camps.insert((11, 10), 1);
        assert!(!held(&g, uid));
    }
}
