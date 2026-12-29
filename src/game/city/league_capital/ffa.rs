//! MPH sets capital-only BBCC at Maximum for FFA. In BBG 7.5.1 this
//! selects OnBCYCityBuiltLegacy (scripts/bbg_script.lua:755-854,4366).
//! Its comparison is per yield. A rich deposit in a different yield never
//! cancels the city's Food or Production floor as it can under Standard.

use super::*;

impl Game {
    // The rules grant the difference as a city modifier. Measure the gap
    // before adding effects from abilities, disasters and adjacent wonders.
    // Do not change the tile or any prices charged to the player.
    pub(in crate::game::city) fn ffa_capital_minimum(
        &self,
        city: &City,
        tile: &Tile,
        income: &mut Yields,
    ) {
        if self.base_ruleset != BaseRuleset::CplPractice
            || self.turn_structure != TurnStructure::Simultaneous
            || self.players[city.owner].team.is_some()
            || !(city.is_capital
                || self.players[city.owner].is_city_state()
                    && city.original_owner == city.owner
                    && self.city_has_palace(city))
            || !matches!(
                tile.terrain.as_str(),
                "grassland" | "plains" | "desert" | "tundra" | "snow"
            )
        {
            return;
        }

        // A hidden strategic gets a conditional city modifier until its
        // reveal. The net shortfall at either time is exactly the gap on
        // ground plus the resource the owner currently sees.
        let base = self.rules.tile_yields(&Tile {
            improvement: None,
            resource: tile
                .resource
                .filter(|&r| self.resource_visible_to(city.owner, r)),
            ..*tile
        });
        if tile.hills {
            income.production += (2.0 - base.production.max(CITY_CENTER_PRODUCTION)).max(0.0);
        } else {
            income.food += (3.0 - base.food.max(CITY_CENTER_FOOD)).max(0.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> Game {
        let mut g = Game::new_with(GameOptions {
            turn_structure: TurnStructure::Simultaneous,
            base_ruleset: BaseRuleset::CplPractice,
            barbarians: false,
            ..GameOptions::new(3, 42, 28, 519_683, 250, 0)
        });
        for pid in 0..3 {
            for unit in g.player_unit_ids(pid) {
                g.remove_unit(unit);
            }
            g.players[pid].civ = "Rome".into();
        }
        g
    }

    fn ground(g: &mut Game, pos: Pos, terrain: &str, hills: bool, resource: Option<&str>) {
        let mut tile = Tile::new(pos);
        tile.terrain = Name::new(terrain);
        tile.hills = hills;
        tile.continent = Some(1);
        tile.resource = resource.map(Name::new);
        *g.map.tiles.get_mut(&pos).unwrap() = tile;
    }

    fn delta(g: &Game, city: u32) -> (f64, f64) {
        let read = |profile| {
            let mut game = g.clone();
            game.duel_trades = profile;
            game.city_yields_before_districts(city, None)
        };
        let normal = read(None);
        let ffa = read(Some(DuelTrades::CplFfa));
        (ffa.food - normal.food, ffa.production - normal.production)
    }

    #[cfg(any())]
    fn all_seats_receive_only_their_original_capitals_gap() {
        let mut g = table();
        let positions = [(3, 4), (15, 4), (28, 4)];
        for (pid, pos) in positions.into_iter().enumerate() {
            ground(&mut g, pos, "grassland", pid == 1, None);
            let home = g.place_city(pid, pos, None);
            let second = (pos.0, pos.1 + 6);
            ground(&mut g, second, "grassland", false, None);
            let other = g.place_city(pid, second, None);
            let expected = if pid == 1 { (0.0, 1.0) } else { (1.0, 0.0) };
            assert_eq!(delta(&g, home), expected);
            assert_eq!(delta(&g, other), (0.0, 0.0));
            g.duel_trades = Some(DuelTrades::CplFfa);
            let view = g.player_decision_view(pid);
            assert_eq!(delta(&view, home), expected);
            assert_eq!(g.modeled_tile_yields(pos), view.modeled_tile_yields(pos));
        }
    }

    #[cfg(any())]
    fn deposits_pay_in_addition_to_the_independent_floor() {
        for (terrain, hills, resource, extra) in [
            ("plains", true, None, (0.0, 0.0)),
            ("desert", false, None, (1.0, 0.0)),
            ("grassland", false, Some("rice"), (0.0, 0.0)),
            ("grassland", false, Some("diamonds"), (1.0, 0.0)),
            ("grassland", true, Some("diamonds"), (0.0, 1.0)),
        ] {
            let mut g = table();
            ground(&mut g, (3, 4), terrain, hills, resource);
            let id = g.place_city(0, (3, 4), None);
            assert_eq!(delta(&g, id), extra, "{terrain} {hills} {resource:?}");
        }
    }

    #[cfg(any())]
    fn resource_reveal_replaces_the_temporary_modifier() {
        let mut g = table();
        ground(&mut g, (3, 4), "grassland", true, Some("coal"));
        let id = g.place_city(0, (3, 4), None);
        assert_eq!(delta(&g, id), (0.0, 1.0));
        g.players[0].techs.insert(crate::name!("industrialization"));
        assert_eq!(delta(&g, id), (0.0, 0.0));
    }

    #[cfg(any())]
    fn minor_capital_included_without_extending_the_rule_to_other_profiles() {
        let mut g = table();
        let minor = g.players.len();
        g.players.push(Player::new(minor, "Buenos Aires", true));
        ground(&mut g, (3, 4), "grassland", false, None);
        let id = g.place_city(minor, (3, 4), None);
        assert!(!g.cities[&id].is_capital);
        assert_eq!(delta(&g, id), (1.0, 0.0));
        g.turn_structure = TurnStructure::Sequential;
        assert_eq!(delta(&g, id), (0.0, 0.0));
        g.turn_structure = TurnStructure::Simultaneous;
        g.base_ruleset = BaseRuleset::Bbg;
        assert_eq!(delta(&g, id), (0.0, 0.0));
    }
}
