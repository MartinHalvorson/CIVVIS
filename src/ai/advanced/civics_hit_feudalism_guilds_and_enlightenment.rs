//! `civics-hit-feudalism-guilds-and-enlightenment`: route Civ VI's four
//! highest-ROI mid-game economic and military civic power spikes in
//! `civic_before_the_next_government` (`src/ai/advanced/research/civic.rs`).
//!
//! **Why (civic tree audit of `data/civics.json` & `src/ai/advanced/research/civic.rs`).**
//! - After `political_philosophy`, `forced_civic` jumps straight into
//!   `government_ladder_goal`, routing Monarchy (`divine_right`) through
//!   `defensive_tactics -> recorded_history -> civil_service -> theology -> divine_right`,
//!   which **completely skips `feudalism`** (`Serfdom` +2 Builder charges =
//!   +67% permanent Builder production efficiency, plus Farm triangle
//!   adjacency) even though `feudalism` only requires `defensive_tactics`.
//! - After unlocking a Tier-2 government (6 slots), `government_ladder_goal`
//!   immediately marches toward Tier-3 governments, skipping:
//!   1. **`guilds`** (`Craftsmen` +100% Industrial Zone adjacency and
//!      `Town Charters` +100% Commercial Hub adjacency — a dead-end branch for
//!      Merchant Republic seats that skipped `divine_right`/`reformed_church`).
//!   2. **`the_enlightenment`** (`Rationalism` +50%/+100% Campus Science,
//!      `Free Market` +50%/+100% Hub/Harbor Gold, `Grand Opera` +50%/+100%
//!      Theater Culture), which `science_enlightenment_civic_goal` previously
//!      routed ONLY for Science seats!
//!   3. **`nationalism`** (+10 Combat Strength Corps & Fleets) during active
//!      major wars once `the_enlightenment` is already learned.
//!
//! **What the gene does.**
//! - Hooks at the tail of `civic_before_the_next_government` (behind
//!   emergency, Culture tourism, Religion, and Diplomatic Statue goals, and
//!   never delaying `political_philosophy` or an immediately researchable
//!   Tier-2/Tier-3 government civic):
//!   1. Routes **`feudalism`** at peace once the empire holds 4+ cities (or
//!      3+ cities when `feudalism` is already available).
//!   2. Routes **`guilds`** at peace once a 6-slot government is online and
//!      the empire owns 2+ Industrial Zones or Commercial Hubs.
//!   3. Routes **`the_enlightenment`** across all lanes at peace once a 6-slot
//!      government is online and 3+ cities hold developed Campus, Hub, Harbor,
//!      or Theater districts.
//!   4. Routes **`nationalism`** during a major war once `the_enlightenment`
//!      and a 6-slot government are held.
//!
//! Opt-in; off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`.

use super::*;

impl AdvancedAi {
    /// Hook in `src/ai/advanced/research/civic.rs`
    /// (`civic_before_the_next_government`): return a high-ROI economic or
    /// military power-spike civic ahead of long government-ladder marches.
    pub(super) fn economic_power_spike_civic_goal(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        available: &[Name],
    ) -> Option<&'static str> {
        if !self.civics_hit_feudalism_guilds_and_enlightenment
            || self.base.minor
            || self.base.barb
            || plan.strategy == GrandStrategy::Recovery
            || plan.threatened_city.is_some()
        {
            return None;
        }
        let player = &g.players[pid];
        if !player
            .civics
            .contains(&crate::name!("political_philosophy"))
        {
            return None;
        }

        let slots = g.gov_slots(pid);
        let capacity = slots.military + slots.economic + slots.diplomatic + slots.wildcard;
        let at_major_war = g.at_war_with_a_major(pid);
        let cids = g.player_city_ids(pid);

        let tier2_available_now = capacity < 6
            && ["divine_right", "exploration", "reformed_church"]
                .iter()
                .any(|c| available.contains(&Name::new(c)));
        let tier3_available_now = capacity < 8
            && ["ideology", "class_struggle", "suffrage", "totalitarianism"]
                .iter()
                .any(|c| available.contains(&Name::new(c)));

        // 1. Feudalism (Serfdom +2 Builder charges + Farm triangles) right
        //    after Political Philosophy once the empire is expanding at peace.
        if !at_major_war
            && !tier2_available_now
            && !player.civics.contains(&crate::name!("feudalism"))
            && g.rules.civics.contains_key("feudalism")
            && (cids.len() >= 4
                || (cids.len() >= 3 && available.contains(&crate::name!("feudalism"))))
        {
            return Some("feudalism");
        }

        // 2. Wartime Corps & Fleets (`nationalism`) once Enlightenment is done.
        if at_major_war
            && capacity >= 6
            && player.civics.contains(&crate::name!("the_enlightenment"))
            && !player.civics.contains(&crate::name!("nationalism"))
            && g.rules.civics.contains_key("nationalism")
            && !tier3_available_now
        {
            return Some("nationalism");
        }

        if at_major_war || capacity < 6 || tier3_available_now {
            return None;
        }

        // 3. Guilds (`craftsmen` +100% IZ / `town_charters` +100% Hub) when
        //    the empire already has 2+ Industrial Zones or Commercial Hubs.
        if !player.civics.contains(&crate::name!("guilds")) && g.rules.civics.contains_key("guilds")
        {
            let iz_or_hub = cids
                .iter()
                .filter(|cid| {
                    g.cities[cid].districts.keys().any(|d| {
                        matches!(
                            g.district_family(*d).as_str(),
                            "industrial_zone" | "commercial_hub"
                        )
                    })
                })
                .count();
            if iz_or_hub >= 2 {
                return Some("guilds");
            }
        }

        // 4. All-lane Enlightenment (Rationalism / Free Market / Grand Opera)
        //    when 3+ cities hold developed Campus, Hub, Harbor, or Theater districts.
        if !player.civics.contains(&crate::name!("the_enlightenment"))
            && g.rules.civics.contains_key("the_enlightenment")
        {
            let qualifying_cities = cids
                .iter()
                .filter(|cid| {
                    let city = &g.cities[cid];
                    let has_econ_district = city.districts.keys().any(|d| {
                        matches!(
                            g.district_family(*d).as_str(),
                            "campus" | "commercial_hub" | "harbor" | "theater_square"
                        )
                    });
                    if !has_econ_district {
                        return false;
                    }
                    city.pop >= 10
                        || city.buildings.iter().any(|b| {
                            g.rules.buildings[b].district.is_some_and(|d| {
                                matches!(
                                    g.district_family(d).as_str(),
                                    "campus" | "commercial_hub" | "harbor" | "theater_square"
                                )
                            })
                        })
                })
                .count();
            if qualifying_cities >= 3 {
                return Some("the_enlightenment");
            }
        }

        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn civic_spike_fixture() -> (Game, Vec<u32>) {
        let mut g = Game::new_full(2, 28, 16, 43_025, 240, 0, false);
        for id in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(id);
        }
        for civic in [
            "code_of_laws",
            "craftsmanship",
            "foreign_trade",
            "early_empire",
            "state_workforce",
            "political_philosophy",
            "games_recreation",
            "defensive_tactics",
        ] {
            g.players[0].civics.insert(Name::new(civic));
        }
        let mut cids = Vec::new();
        for (i, x) in [3, 8, 13, 18].into_iter().enumerate() {
            cids.push(g.found_city_for(
                0,
                crate::hex::offset_to_axial(x, 6 + (i as i32 % 2) * 3),
                None,
            ));
        }
        g.found_city_for(1, crate::hex::offset_to_axial(25, 8), None);
        g.board_written();
        (g, cids)
    }

    fn peaceful_plan() -> StrategicPlan {
        StrategicPlan {
            strategy: GrandStrategy::Expansion,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 8,
            assessed_turn: 0,
        }
    }

    #[test]
    fn off_is_silent() {
        let (g, _) = civic_spike_fixture();
        let available = g.available_civics(0);
        let plan = peaceful_plan();
        let ai = AdvancedAi::new();
        assert!(!ai.civics_hit_feudalism_guilds_and_enlightenment);
        assert!(!AdvancedAi::legacy().civics_hit_feudalism_guilds_and_enlightenment);
        assert!(ai
            .economic_power_spike_civic_goal(&g, 0, &plan, &available)
            .is_none());
    }

    #[test]
    fn routes_feudalism_then_guilds_then_enlightenment_across_lanes() {
        let (mut g, cids) = civic_spike_fixture();
        let plan = peaceful_plan();
        let mut ai = AdvancedAi::new();
        ai.enable_civics_hit_feudalism_guilds_and_enlightenment();

        // 1. After Political Philosophy with 4 cities, hits Feudalism (Serfdom).
        let available = g.available_civics(0);
        assert_eq!(
            ai.economic_power_spike_civic_goal(&g, 0, &plan, &available),
            Some("feudalism")
        );

        // 2. After Tier-2 government (Merchant Republic) and 2 Industrial Zones, hits Guilds.
        for civic in ["feudalism", "medieval_faires", "mercenaries", "exploration"] {
            g.players[0].civics.insert(Name::new(civic));
        }
        g.players[0].government = Some("merchant_republic".to_string());
        for &cid in &cids[..2] {
            let pos = g.nbrs(g.cities[&cid].pos).into_iter().next().unwrap();
            if let Some(t) = g.map.tiles.get_mut(&pos) {
                t.owner_city = Some(cid);
                t.district = Some(crate::name!("industrial_zone"));
            }
            let city = g.cities.get_mut(&cid).unwrap();
            if !city.owned_tiles.contains(&pos) {
                city.owned_tiles.push(pos);
            }
            city.districts.insert(crate::name!("industrial_zone"), pos);
        }
        g.board_written();
        let available = g.available_civics(0);
        assert_eq!(
            ai.economic_power_spike_civic_goal(&g, 0, &plan, &available),
            Some("guilds")
        );

        // 3. After Guilds with 3 developed Commercial Hubs in Expansion lane, hits Enlightenment.
        g.players[0].civics.insert(crate::name!("guilds"));
        for &cid in &cids[..3] {
            let pos = g.nbrs(g.cities[&cid].pos).into_iter().nth(2).unwrap();
            if let Some(t) = g.map.tiles.get_mut(&pos) {
                t.owner_city = Some(cid);
                t.district = Some(crate::name!("commercial_hub"));
            }
            let city = g.cities.get_mut(&cid).unwrap();
            if !city.owned_tiles.contains(&pos) {
                city.owned_tiles.push(pos);
            }
            city.districts.insert(crate::name!("commercial_hub"), pos);
            city.buildings.push(crate::name!("market"));
        }
        g.board_written();
        let available = g.available_civics(0);
        assert_eq!(
            ai.economic_power_spike_civic_goal(&g, 0, &plan, &available),
            Some("the_enlightenment")
        );
    }
}
