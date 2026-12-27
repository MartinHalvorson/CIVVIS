//! `beliefs-read-the-holy-board`: honestly price Holy Site adjacency pantheons
//! (`Dance of the Aurora`, `Desert Folklore`, `Sacred Path`) from candidate
//! Holy Site plots, and stop blindly choosing `Work Ethic` ahead of
//! `Choral Music` (+6 Culture per Holy Site) and `Feed the World` (+6 Food /
//! +4 Housing per Holy Site) when our Holy Sites have low (`< +3`) adjacency.
//!
//! **Why (`src/ai/empire_turn.rs:183, 475`).**
//! 1. `pantheon_effect_reach` currently prices `holy_site_tundra_faith`
//!    (`Dance of the Aurora`), `holy_site_desert_faith` (`Desert Folklore`),
//!    and `holy_site_jungle_faith` (`Sacred Path`) at **`0.0`**, so Tundra,
//!    Desert, and Rainforest starts ignore the strongest Faith/Production
//!    snowball pantheons in Civ VI in favor of minor 2-tile camp/quarry yields.
//! 2. `FoundReligion` uses a static list starting with `work_ethic` #1 on
//!    every board — even when the empire's Holy Sites have `+0` or `+1`
//!    adjacency! On a `+1` Holy Site, `Work Ethic` pays `+1` Production while
//!    `Choral Music` pays `+6` Culture (Shrine + Temple) and `Feed the World`
//!    pays `+6` Food and `+4` Housing per city!
//!
//! **What the gene does.**
//! 1. In `pantheon_effect_reach`: for `holy_site_tundra_faith`,
//!    `holy_site_desert_faith`, and `holy_site_jungle_faith`, evaluates every
//!    legal Holy Site site inside city work range of each owned city and takes
//!    the maximum adjacent matching terrain/feature count per city (firing
//!    only when the best site yields `>= 3` bonus adjacency, scaled by `1.4`
//!    to reflect `Scripture` / `Work Ethic` compounding).
//! 2. In `FoundReligion`: inspects standing Holy Sites' Faith adjacency (and
//!    best available Holy Site plot if none yet stands). Keeps `work_ethic`
//!    #1 when adjacency `>= 3.0`, and otherwise promotes `choral_music` and
//!    `feed_the_world` ahead of `work_ethic`.
//!
//! Opt-in (`Kind::OptIn`, off by default in `BasicAi::new()`,
//! `AdvancedAi::new()`, and `AdvancedAi::legacy()`).

use crate::ai::BasicAi;
use crate::game::Game;

/// Minimum single-city Holy Site adjacency gain before a biome Holy Site
/// pantheon (`Dance of the Aurora`, `Desert Folklore`, `Sacred Path`) scores
/// on `pantheon_effect_reach`.
const MIN_BIOME_HOLY_SITE_ADJ: usize = 3;

/// Minimum average/best Holy Site Faith adjacency for `Work Ethic` to outrank
/// `Choral Music` (+6 Culture) and `Feed the World` (+6 Food / +4 Housing).
const WORK_ETHIC_MIN_ADJ: f64 = 3.0;

impl BasicAi {
    /// Honest per-city best-site reach for `Dance of the Aurora`,
    /// `Desert Folklore`, and `Sacred Path`. Returns `0.0` when
    /// `beliefs-read-the-holy-board` is off or no city has a `>= +3` biome
    /// Holy Site plot.
    pub(crate) fn holy_site_pantheon_reach(&self, g: &Game, pid: usize, effect: &str) -> f64 {
        if !self.beliefs_read_the_holy_board {
            return 0.0;
        }
        let matches_tile = |tile: &crate::world::Tile| -> bool {
            match effect {
                "holy_site_tundra_faith" => tile.terrain == "tundra",
                "holy_site_desert_faith" => tile.terrain == "desert",
                "holy_site_jungle_faith" => tile.feature.as_deref() == Some("rainforest"),
                _ => false,
            }
        };

        let mut total = 0.0_f64;
        let mut best_any = 0usize;
        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            let mut best_city = 0usize;
            for &pos in &city.owned_tiles {
                if pos == city.pos
                    || g.wdist_capped(city.pos, pos, crate::game::CITY_WORK_RANGE)
                        > crate::game::CITY_WORK_RANGE
                {
                    continue;
                }
                let Some(tile) = g.map.get(pos) else {
                    continue;
                };
                if tile.district.is_some()
                    || tile.wonder.is_some()
                    || matches!(
                        tile.terrain.as_str(),
                        "coast" | "ocean" | "lake" | "mountain"
                    )
                {
                    continue;
                }
                let adj = g
                    .nbrs(pos)
                    .into_iter()
                    .filter(|&n| g.map.get(n).is_some_and(matches_tile))
                    .count();
                best_city = best_city.max(adj);
            }
            best_any = best_any.max(best_city);
            if best_city >= MIN_BIOME_HOLY_SITE_ADJ {
                total += best_city as f64;
            }
        }
        if best_any < MIN_BIOME_HOLY_SITE_ADJ {
            return 0.0;
        }
        total * 1.4
    }

    /// Best/average standing Holy Site Faith adjacency for `pid` (checking
    /// standing Holy Sites first, and otherwise best legal candidate site).
    pub(crate) fn holy_site_work_ethic_adjacency(g: &Game, pid: usize) -> f64 {
        let mut standing_sum = 0.0_f64;
        let mut standing_count = 0usize;
        let holy = crate::name!("holy_site");
        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            for (&dist, &pos) in &city.districts {
                if g.district_family(dist) == holy {
                    let faith = g.district_yields(&dist, pos).faith;
                    standing_sum += faith;
                    standing_count += 1;
                }
            }
        }
        if standing_count > 0 {
            return standing_sum / standing_count as f64;
        }
        // Fallback when founding via Stonehenge or before a Holy Site is read:
        // inspect best legal Holy Site yield in any owned city.
        let mut best = 0.0_f64;
        for cid in g.player_city_ids(pid) {
            for pos in g.district_sites(cid, holy) {
                best = best.max(g.district_yields(&holy, pos).faith);
            }
        }
        best
    }

    /// Ordered follower beliefs for `FoundReligion`. Identical to stock order
    /// when `beliefs-read-the-holy-board` is off; when on, keeps `work_ethic`
    /// #1 only when Holy Site adjacency clears `>= 3.0`, otherwise preferring
    /// `choral_music` and `feed_the_world`.
    pub(crate) fn follower_belief_order(&self, g: &Game, pid: usize) -> Vec<String> {
        let listed: [&str; 6] = if self.beliefs_read_the_holy_board
            && Self::holy_site_work_ethic_adjacency(g, pid) < WORK_ETHIC_MIN_ADJ
        {
            [
                "choral_music",
                "feed_the_world",
                "work_ethic",
                "jesuit_education",
                "religious_community",
                "zen_meditation",
            ]
        } else {
            [
                "work_ethic",
                "choral_music",
                "feed_the_world",
                "jesuit_education",
                "religious_community",
                "zen_meditation",
            ]
        };
        let mut followers: Vec<String> = listed
            .into_iter()
            .filter(|belief| g.rules.beliefs.follower.contains_key(belief))
            .map(str::to_string)
            .collect();
        for belief in g.rules.beliefs.follower.keys() {
            if !followers.iter().any(|known| *known == *belief) {
                followers.push(belief.to_string());
            }
        }
        followers
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::advanced::AdvancedAi;

    fn tundra_start_board() -> (Game, u32) {
        let mut g = Game::new_full(2, 32, 20, 91_203, 250, 0, false);
        g.units.clear();
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
        }
        let cap_pos = crate::hex::offset_to_axial(10, 10);
        let cap = g.found_city_for(0, cap_pos, None);
        g.found_city_for(1, crate::hex::offset_to_axial(26, 16), None);
        let hs_site = crate::hex::offset_to_axial(11, 10);
        for pos in std::iter::once(hs_site).chain(g.nbrs(hs_site)) {
            if let Some(tile) = g.map.tiles.get_mut(&pos) {
                tile.terrain = crate::name!("tundra");
                tile.owner_city = Some(cap);
                if !g.cities[&cap].owned_tiles.contains(&pos) {
                    g.cities.get_mut(&cap).unwrap().owned_tiles.push(pos);
                }
            }
        }
        g.board_written();
        (g, cap)
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!BasicAi::new().beliefs_read_the_holy_board);
        assert!(!AdvancedAi::new().base.beliefs_read_the_holy_board);
        assert!(!AdvancedAi::legacy().base.beliefs_read_the_holy_board);
        let mut ai = AdvancedAi::new();
        ai.enable_beliefs_read_the_holy_board();
        assert!(ai.base.beliefs_read_the_holy_board);
        ai.disable_beliefs_read_the_holy_board();
        assert!(!ai.base.beliefs_read_the_holy_board);
    }

    #[test]
    fn prices_dance_of_the_aurora_on_tundra_and_ranks_follower_by_adjacency() {
        let (mut g, cap) = tundra_start_board();
        let off = BasicAi::new();
        assert_eq!(
            off.holy_site_pantheon_reach(&g, 0, "holy_site_tundra_faith"),
            0.0,
            "off: biome Holy Site pantheon scores 0"
        );

        let mut on = BasicAi::new();
        on.beliefs_read_the_holy_board = true;
        let reach = on.holy_site_pantheon_reach(&g, 0, "holy_site_tundra_faith");
        assert!(
            reach >= 7.0,
            "on: +6 Tundra Holy Site ring should score strongly for Dance of the Aurora, got {reach}"
        );

        // Flat +0 Holy Site: off picks work_ethic first; on picks choral_music first.
        let flat_pos = crate::hex::offset_to_axial(10, 12);
        for pos in std::iter::once(flat_pos).chain(g.nbrs(flat_pos)) {
            if let Some(tile) = g.map.tiles.get_mut(&pos) {
                tile.terrain = crate::name!("grassland");
                tile.feature = None;
                tile.owner_city = Some(cap);
            }
        }
        g.map.tiles.get_mut(&flat_pos).unwrap().district = Some(crate::name!("holy_site"));
        g.cities
            .get_mut(&cap)
            .unwrap()
            .districts
            .insert(crate::name!("holy_site"), flat_pos);
        g.board_written();

        assert_eq!(
            off.follower_belief_order(&g, 0).first().map(String::as_str),
            Some("work_ethic")
        );
        assert_eq!(
            on.follower_belief_order(&g, 0).first().map(String::as_str),
            Some("choral_music"),
            "on: flat +0 Holy Site chooses Choral Music ahead of Work Ethic"
        );

        // Surround Holy Site with 4 mountains (+4 Faith adjacency): Work Ethic returns to #1!
        for pos in g.nbrs(flat_pos).into_iter().take(4) {
            if pos != g.cities[&cap].pos {
                if let Some(tile) = g.map.tiles.get_mut(&pos) {
                    tile.terrain = crate::name!("mountain");
                }
            }
        }
        g.board_written();
        assert_eq!(
            on.follower_belief_order(&g, 0).first().map(String::as_str),
            Some("work_ethic"),
            "on: +4 mountain Holy Site keeps Work Ethic #1"
        );
    }
}
