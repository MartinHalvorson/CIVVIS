//! `launcher-war-raids-without-a-capture` (opt-in): a declaration of war on a
//! decisive space racer whose Spaceport our soldiers reach is not held by
//! `declaration-needs-a-capture`. That war is fought for the pad, not a city.
//!
//! ## Why
//!
//! Live Deity civvis-t11-20261211T192702Z (six players, every victory on) lost
//! to England's Science Victory at turn 174 with 19 of the 20 Diplomatic
//! Victory points it needed; our own clock missed by about seven turns. At
//! turn 153 England had landed two space projects and
//! `launcher-war-serves-every-lane` named the war: "2 space projects landed
//! and a pad standing; 1057 power against their steady 745". The capture gate
//! held it the same turn: "the best city, Plymouth, reads 0% within 10 turns
//! (calibrated; raw 0%; needs 50%), walls 400, a corps of 14 of the 14 within
//! reach, and nothing in the corps opens it". England's Liverpool pad stood
//! seven tiles from our nearest city. England landed its third and fourth
//! projects by turn 164 and arrived at 174.
//!
//! The launcher war's own line reads "its pads are raided, not besieged"
//! (`launcher_war_opening`), yet it passed the same capture test as a war of
//! conquest. The gate's census (`declaration_needs_a_capture.rs`) counted
//! what the 48 non-faith wars took, and it was no city; it did not count the
//! racer's clock. A pillaged pad "builds no space project until it is
//! repaired" (`war-raids-the-pads`), the effect of a successful Disrupt
//! Rocketry, and a pad our soldiers already reach needs no breach.
//!
//! ## The rule
//!
//! With this gene and `declaration-needs-a-capture` on, the gate lets a
//! declaration on `target` through, without a capture reading and without
//! the treasury runway that prices one, when:
//!
//! - `target` is a decisive space racer ([`AdvancedAi::decisive_space_racers`]:
//!   two projects landed, or a science race reading 80) that has not launched
//!   the Exoplanet Expedition, which no raid stops;
//! - a Spaceport of theirs we have seen stands unpillaged
//!   ([`AdvancedAi::standing_pads`]);
//! - at least [`PAD_RAID_BODIES`] of our land soldiers with
//!   [`super::PAD_RAIDER_MIN_HP`] health, none embarked and none a city's
//!   lone garrison, stand within [`super::PAD_RAID_REACH`] tiles of that pad,
//!   the reach `war-raids-the-pads` walks from;
//! - no city of ours is falling.
//!
//! Every other gate on the war still decides it: the edge, the friendship,
//! the lane. Off, or with the capture gate off, nothing reads it.

use crate::ai::advanced::AdvancedAi;

/// Land soldiers of ours that must stand within [`PAD_RAID_REACH`] of a pad:
/// one raider and one to take its place when the city's strike drives it off.
pub(crate) const PAD_RAID_BODIES: usize = 2;

impl AdvancedAi {}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::Arc;

    use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
    use crate::ai::advanced::AdvancedAi;
    use crate::game::{Game, ObservedWarTypes};
    use crate::Pos;

    /// Player 1's walled city, with a garrison and no breaker in reach.
    const TARGET: Pos = (18, 8);
    /// Its Spaceport, two tiles toward us.
    const PAD: Pos = (16, 8);

    /// Open grassland: our city at (2, 8); player 1, met and at peace,
    /// holds [`TARGET`] behind 200 walls with a Spearman in it and a
    /// Spaceport at [`PAD`] we have seen, with `projects` landed. A Formal
    /// War on player 1 is legal this turn.
    fn racer(projects: &[&str]) -> Game {
        let mut g = Game::new_full(2, 36, 22, 4_175, 300, 0, false);
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        g.barb_camps.clear();
        g.barb_naval_camps.clear();
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
        }
        g.found_city_for(0, (2, 8), None);
        let target = g.found_city_for(1, TARGET, None);
        {
            let city = g.cities.get_mut(&target).unwrap();
            city.buildings.push(crate::name!("walls"));
            city.wall_hp = 200;
            city.districts.insert(crate::name!("spaceport"), PAD);
        }
        let tile = g.map.tiles.get_mut(&PAD).unwrap();
        tile.owner_city = Some(target);
        tile.district = Some(crate::name!("spaceport"));
        tile.pillaged = false;
        Arc::make_mut(&mut g.observed_city_max_wall_hp).insert(target, 200);
        Arc::make_mut(&mut g.observed_city_strength).insert(target, 40.0);
        g.spawn_test_unit("spearman", 1, TARGET);
        g.players[0].explored.insert(PAD);
        for project in projects {
            g.players[1].science_projects.insert(project.to_string());
        }
        for pid in 0..2 {
            g.players[pid].met.insert(1 - pid);
        }
        g.record_contact(0, 1);
        g.current = 0;
        g.turn = 153;
        Arc::make_mut(&mut g.host_war_type_permissions).insert(
            (0, 1),
            ObservedWarTypes {
                turn: 153,
                permissions: BTreeMap::from([
                    ("DECLARE_FORMAL_WAR".to_string(), true),
                    ("DECLARE_SURPRISE_WAR".to_string(), true),
                ]),
            },
        );
        assert!(!g.is_at_war(0, 1));
        g
    }

    const MOON: [&str; 2] = ["launch_earth_satellite", "launch_moon_landing"];

    /// Two Swordsmen `distance` tiles west of the pad.
    fn raiders(g: &mut Game, distance: i32) {
        g.spawn_test_unit("swordsman", 0, (PAD.0 - distance, 8));
        g.spawn_test_unit("swordsman", 0, (PAD.0 - distance, 9));
    }

    fn seat(capture: bool, raids: bool) -> AdvancedAi {
        let mut ai = AdvancedAi::new();
        if capture {
            ai.enable_declaration_needs_a_capture();
        }
        if raids {}
        ai
    }
}
