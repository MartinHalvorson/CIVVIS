//! What must hold of cities, tiles and units whatever happened this turn.
//!
//! The checks in `turns.rs` ask who did what to whom. These ask whether what is
//! left could have been built, worked or reached at all: a rule that is only
//! tested when something is placed says nothing once the ground under it, or the
//! building beside it, has changed.
use std::collections::BTreeMap;

use civvis::game::{City, Game};
use civvis::name::Name;
use civvis::world::Tile;
use civvis::Pos;

use super::turns::{Before, Reported};
use super::Findings;

/// Turns between two passes of the check that asks the engine to plan again.
const REPLAN_TURNS: u32 = 10;
/// Before the Industrial Era every step costs at least one movement point, on a
/// road too, so a unit cannot cover more tiles than it has points. Generals,
/// policies, beliefs and Golden Ages add at most this many.
const MOST_EXTRA_MOVES: f64 = 4.0;
const INDUSTRIAL_ERA: usize = 4;

/// Whether the city holds `wanted` or the unique building that replaces it.
fn holds(g: &Game, city: &City, wanted: Name) -> bool {
    city.buildings
        .iter()
        .any(|held| *held == wanted || g.rules.buildings[*held].replaces == Some(wanted))
}

pub(super) fn audit_standing(
    g: &Game,
    before: &Before,
    reported: &mut Reported,
    found: &mut Findings,
) {
    audit_buildings(g, before, reported, found);
    audit_reach(g, before, found);
    audit_citizens(g, before, reported, found);
    audit_ground(g, before.turn, reported, found);
}

fn audit_buildings(g: &Game, before: &Before, reported: &mut Reported, found: &mut Findings) {
    let turn = before.turn;
    for city in g.cities.values() {
        for building in &city.buildings {
            let spec = &g.rules.buildings[*building];
            if let Some(missing) = spec.requires.iter().find(|need| !holds(g, city, **need)) {
                reported.violation(
                    found,
                    "a building without the building it needs",
                    format!("{} {building}", city.id),
                    format!("t{turn} {building} in {} needs {missing}", city.name),
                );
            }
            if !spec.requires_any.is_empty()
                && !spec.requires_any.iter().any(|need| holds(g, city, *need))
            {
                reported.violation(
                    found,
                    "a building without any building it needs",
                    format!("{} {building}", city.id),
                    format!(
                        "t{turn} {building} in {} needs one of {:?}",
                        city.name, spec.requires_any
                    ),
                );
            }
            if let Some(rival) = spec.excludes.iter().find(|other| holds(g, city, **other)) {
                reported.violation(
                    found,
                    "two buildings that exclude each other",
                    format!("{} {building}", city.id),
                    format!("t{turn} {building} and {rival} in {}", city.name),
                );
            }
        }
        let most = g.city_max_wall_hp(city);
        if city.wall_hp > most || city.wall_hp < 0 {
            reported.violation(
                found,
                "wall strength out of range",
                city.id.to_string(),
                format!("t{turn} {}: {} of {most}", city.name, city.wall_hp),
            );
        }
        if let Some(had) = before.population.get(&city.id) {
            // One from its Food, one from Angkor Wat or a village, and one from
            // each city Theodoric's Goths found nearby.
            let founded = if g.has_ability(city.owner, "mer_gothic_migration") {
                let new = |other: &&City| {
                    other.owner == city.owner && !before.population.contains_key(&other.id)
                };
                g.cities.values().filter(new).count() as i32
            } else {
                0
            };
            if city.pop > had + 2 + founded {
                found.violation(
                    "a city grew by more than two in a turn",
                    format!("t{turn} {}: {had} to {}", city.name, city.pop),
                );
            }
        }
    }
}

/// Whether a step here can cost less than a point, or the unit sails at a speed
/// of its own.
fn fast_ground(g: &Game, pos: Pos) -> bool {
    g.map
        .tiles
        .get(&pos)
        .is_some_and(|tile| tile.road >= 3 || g.rules.is_water(tile))
}

/// How far the player's own units came, while a road cannot yet shorten a step.
fn audit_reach(g: &Game, before: &Before, found: &mut Findings) {
    if g.world_era >= INDUSTRIAL_ERA {
        return;
    }
    let pid = before.pid;
    for id in g.player_unit_ids(pid) {
        let unit = &g.units[&id];
        let Some(from) = before.position_of(id, pid) else {
            continue;
        };
        let spec = &g.rules.units[unit.kind];
        if unit.kind == "trader" || spec.domain.as_deref() == Some("air") {
            continue;
        }
        // Closing borders move a unit out, however far the nearest free plot is.
        if before
            .landowner(from)
            .is_some_and(|owner| owner != pid && !g.is_at_war(pid, owner))
        {
            continue;
        }
        // A player's roads can be ahead of the world's era.
        let mut route = before.ground_walked(g, id);
        route.extend([from, unit.pos]);
        if route.into_iter().any(|pos| fast_ground(g, pos)) {
            continue;
        }
        let apart = g.wdist(from, unit.pos);
        if f64::from(apart) > spec.moves + MOST_EXTRA_MOVES {
            found.violation(
                "a unit went further than it can move",
                format!(
                    "t{} {}: {} {id} from {from:?} to {:?}, {apart} tiles",
                    before.turn, g.players[pid].civ, unit.kind, unit.pos
                ),
            );
        }
    }
}

fn audit_citizens(g: &Game, before: &Before, reported: &mut Reported, found: &mut Findings) {
    let turn = before.turn;
    for id in g.player_unit_ids(before.pid) {
        let unit = &g.units[&id];
        // A Corps keeps the promotions of both its units and the higher level, as
        // four of four did in live games where the two differed.
        if unit.formation == 0 && unit.promotions.len() as i32 > unit.level {
            reported.violation(
                found,
                "more promotions than levels",
                id.to_string(),
                format!(
                    "t{turn} {} {id}: level {}, {:?}",
                    unit.kind, unit.level, unit.promotions
                ),
            );
        }
    }
    if !turn.is_multiple_of(REPLAN_TURNS) {
        return;
    }
    let mut worked: BTreeMap<Pos, u32> = BTreeMap::new();
    for id in g.player_city_ids(before.pid) {
        let city = &g.cities[&id];
        let plan = g.city_citizen_plan(id);
        let busy = plan.worked_tiles.len() + plan.specialists.len();
        if busy as i32 > city.pop {
            reported.violation(
                found,
                "more citizens at work than live in the city",
                id.to_string(),
                format!("t{turn} {}: {busy} of {}", city.name, city.pop),
            );
        }
        for pos in plan.worked_tiles {
            let fault = if worked.insert(pos, id).is_some() {
                "a tile worked twice"
            } else if !city.owned_tiles.contains(&pos) {
                "a citizen on a tile the city does not own"
            } else if g.wdist(city.pos, pos) > 3 {
                "a citizen more than three tiles out"
            } else {
                continue;
            };
            reported.violation(
                found,
                fault,
                format!("{pos:?}"),
                format!("t{turn} {} at {pos:?}", city.name),
            );
        }
    }
}

/// Whether `improvement` may stand on `tile`: Civ VI asks for one of a terrain,
/// a feature or a resource from its lists, and any ground will do without them.
fn may_stand(g: &Game, improvement: Name, tile: &Tile) -> bool {
    let spec = &g.rules.improvements[improvement];
    let on_resource = tile.resource.is_some_and(|resource| {
        spec.resources.contains(&resource)
            || g.rules
                .resources
                .get(resource.as_str())
                .is_some_and(|spec| spec.improvement == improvement.as_str())
    });
    let on_feature = tile.feature.is_some_and(|feature| {
        spec.feature.contains(&feature) || spec.feature_after_civic.contains_key(feature.as_str())
    });
    // Canada farms Tundra, and whoever takes its city keeps the Farm.
    let canadian = improvement == "farm"
        && tile.terrain == "tundra"
        && g.players.iter().any(|player| player.civ == "Canada");
    // The league opens the Desert to Mali in the same way.
    let malian = improvement == "farm"
        && tile.terrain == "desert"
        && g.base_ruleset.uses_bbg()
        && g.players.iter().any(|player| player.civ == "Mali");
    // An eruption takes a Bonus resource and may leave the improvement on it, pillaged
    // (docs/FIDELITY.md, 52 of 81 in live games).
    let on_ash = tile.resource.is_none()
        && !spec.resources.is_empty()
        && (g.nbrs(tile.pos).into_iter())
            .any(|beside| (g.map.get(beside)).is_some_and(|tile| g.rules.is_volcano(tile)));
    canadian
        || malian
        || on_ash
        || (spec.terrain.is_empty() && spec.feature.is_empty() && spec.resources.is_empty())
        || spec.terrain.contains(&tile.terrain)
        || on_feature
        || on_resource
}

/// What stands on owned land, and on what.
fn audit_ground(g: &Game, turn: u32, reported: &mut Reported, found: &mut Findings) {
    for (pos, tile) in g.map.tiles.iter() {
        let (Some(city), Some(improvement)) = (tile.owner_city, tile.improvement) else {
            continue;
        };
        let fault = if matches!(improvement.as_str(), "goody_hut" | "barbarian_camp") {
            "a village or an Outpost inside borders"
        } else if !may_stand(g, improvement, tile) {
            "an improvement on ground it cannot stand on"
        } else {
            continue;
        };
        let owner = g
            .cities
            .get(&city)
            .map_or("nobody", |city| g.players[city.owner].civ.as_str());
        reported.violation(
            found,
            fault,
            format!("{pos:?} {improvement}"),
            format!(
                "t{turn} {improvement} of {owner} at {pos:?}: {} {:?} hills {} {:?}",
                tile.terrain, tile.feature, tile.hills, tile.resource
            ),
        );
    }
}

#[cfg(test)]
mod tests {
    use civvis::game::{Game, GameOptions};
    use civvis::name::Name;
    use civvis::Pos;

    use super::super::turns::{Before, Reported};
    use super::{audit_standing, Findings};

    /// A board with one city-state on it, the only city there is at setup.
    fn board() -> (Game, u32) {
        let g = Game::new_with(GameOptions::new(2, 24, 16, 6_106, 250, 1));
        let city = *g.cities.keys().next().expect("a city-state's city");
        (g, city)
    }

    fn violations(g: &Game, before: &Before) -> Vec<String> {
        let mut found = Findings::default();
        audit_standing(g, before, &mut Reported::default(), &mut found);
        found.violations.into_keys().collect()
    }

    /// What the checks say once `change` has happened during player 0's turn.
    fn after(change: impl FnOnce(&mut Game, u32)) -> Vec<String> {
        let (mut g, city) = board();
        let before = Before::read(&g, 0);
        change(&mut g, city);
        violations(&g, &before)
    }

    fn build(g: &mut Game, city: u32, buildings: &[&str]) {
        let city = g.cities.get_mut(&city).unwrap();
        city.buildings
            .extend(buildings.iter().map(|name| Name::new(name)));
    }

    /// A bare grassland tile of the city, off its centre.
    fn field(g: &mut Game, city: u32) -> Pos {
        let city = &g.cities[&city];
        let pos = *city
            .owned_tiles
            .iter()
            .find(|pos| **pos != city.pos)
            .expect("a second tile");
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = civvis::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        pos
    }

    #[test]
    fn a_new_board_breaks_no_rule() {
        assert!(after(|_, _| ()).is_empty());
    }

    #[test]
    fn a_building_needs_what_it_is_built_on() {
        assert_eq!(
            after(|g, city| build(g, city, &["university"])),
            ["a building without the building it needs"]
        );
        assert!(after(|g, city| build(g, city, &["library", "university"])).is_empty());
    }

    #[test]
    fn a_stable_and_a_barracks_are_reported() {
        assert_eq!(
            after(|g, city| build(g, city, &["stable", "barracks"])),
            ["two buildings that exclude each other"]
        );
    }

    #[test]
    fn a_city_may_grow_by_two_in_a_turn_and_no_more() {
        assert!(after(|g, city| g.cities.get_mut(&city).unwrap().pop += 2).is_empty());
        assert_eq!(
            after(|g, city| g.cities.get_mut(&city).unwrap().pop += 3),
            ["a city grew by more than two in a turn"]
        );
    }

    #[test]
    fn walls_hold_no_more_than_they_can() {
        assert_eq!(
            after(|g, city| g.cities.get_mut(&city).unwrap().wall_hp = 9_999),
            ["wall strength out of range"]
        );
    }

    #[test]
    fn a_farm_needs_ground_a_farm_can_stand_on() {
        for (terrain, feature, legal) in [
            ("grassland", None, true),
            ("desert", None, false),
            ("desert", Some("floodplains"), true),
        ] {
            let found = after(|g, city| {
                let pos = field(g, city);
                let tile = g.map.tiles.get_mut(&pos).unwrap();
                tile.terrain = Name::new(terrain);
                tile.feature = feature.map(Name::new);
                tile.improvement = Some(civvis::name!("farm"));
            });
            assert_eq!(found.is_empty(), legal, "{terrain} {feature:?}: {found:?}");
        }
    }

    #[test]
    fn a_village_inside_borders_is_reported() {
        for site in ["goody_hut", "barbarian_camp"] {
            let found = after(|g, city| {
                let pos = field(g, city);
                g.map.tiles.get_mut(&pos).unwrap().improvement = Some(Name::new(site));
            });
            assert_eq!(found, ["a village or an Outpost inside borders"], "{site}");
        }
    }

    #[test]
    fn a_unit_that_jumps_across_the_map_is_reported() {
        let (mut g, _) = board();
        let before = Before::read(&g, 0);
        let unit = g.player_unit_ids(0)[0];
        let from = g.units[&unit].pos;
        let far = g
            .map
            .tiles
            .keys()
            .copied()
            // A ship's speed is not judged, nor is a unit's at sea.
            .filter(|pos| !super::fast_ground(&g, *pos))
            .max_by_key(|pos| g.wdist(from, *pos))
            .unwrap();
        g.units.get_mut(&unit).unwrap().pos = far;
        assert!(violations(&g, &before)
            .iter()
            .any(|key| key == "a unit went further than it can move"));
    }

    #[test]
    fn a_unit_has_no_more_promotions_than_levels() {
        let found = after(|g, _| {
            let id = g.player_unit_ids(0)[0];
            let unit = g.units.get_mut(&id).unwrap();
            unit.level = 1;
            unit.promotions
                .extend(["battlecry", "tortoise"].map(Name::new));
        });
        assert_eq!(found, ["more promotions than levels"]);
    }
}
