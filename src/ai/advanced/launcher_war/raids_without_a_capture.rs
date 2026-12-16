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

use std::cmp::Reverse;

use super::{PAD_RAIDER_MIN_HP, PAD_RAID_REACH};
use crate::ai::advanced::AdvancedAi;
use crate::game::Game;
use crate::think;
use crate::Pos;

/// Land soldiers of ours that must stand within [`PAD_RAID_REACH`] of a pad:
/// one raider and one to take its place when the city's strike drives it off.
pub(crate) const PAD_RAID_BODIES: usize = 2;

impl AdvancedAi {
    /// `launcher-war-raids-without-a-capture`: the pad of `target` the most of
    /// our soldiers reach, and how many reach it, when the waiver holds.
    /// `None` with the gene off.
    pub(crate) fn pad_raid_in_reach(
        &self,
        g: &Game,
        pid: usize,
        target: usize,
    ) -> Option<(Pos, usize)> {
        if !self.launcher_war_raids_without_a_capture {
            return None;
        }
        let racer = g.players.get(target)?;
        if racer.science_projects.contains("exoplanet_expedition")
            || !self.decisive_space_racers(g, pid).contains(&target)
            || Self::our_cities_falling(g, pid)
        {
            return None;
        }
        let soldiers: Vec<Pos> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| {
                let unit = &g.units[uid];
                let spec = &g.rules.units[unit.kind];
                spec.class == "military"
                    && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
                    && unit.hp >= PAD_RAIDER_MIN_HP
                    && unit.linked_to.is_none()
                    && !g.is_embarked(unit)
                    && !Self::lone_garrison(g, pid, *uid)
            })
            .map(|uid| g.units[&uid].pos)
            .collect();
        // Healthy siege bombers already in strike range (or 1 rebase from a
        // friendly air base in strike range) can pillage a Spaceport directly
        // without breaching city walls.
        let bombers: Vec<(u32, Pos, i32, i32)> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter_map(|uid| {
                let unit = &g.units[&uid];
                let spec = &g.rules.units[unit.kind];
                (spec.domain.as_deref() == Some("air")
                    && spec.promotion_class == "air_bomber"
                    && unit.hp >= PAD_RAIDER_MIN_HP)
                    .then(|| (uid, unit.pos, spec.range, g.air_rebase_range(uid)))
            })
            .collect();
        let air_bases: Vec<Pos> = if bombers.is_empty() {
            Vec::new()
        } else {
            g.player_city_ids(pid)
                .into_iter()
                .flat_map(|cid| {
                    let city = &g.cities[&cid];
                    let aerodrome = city
                        .districts
                        .iter()
                        .find(|(d, _)| g.district_family(**d) == "aerodrome")
                        .map(|(_, pos)| *pos);
                    std::iter::once(city.pos).chain(aerodrome)
                })
                .collect()
        };
        Self::standing_pads(g, pid, target)
            .into_iter()
            .map(|pad| {
                let land_bodies = soldiers
                    .iter()
                    .filter(|pos| g.wdist(**pos, pad) <= PAD_RAID_REACH)
                    .count();
                let air_bodies: usize = bombers
                    .iter()
                    .map(|&(_uid, pos, strike_range, rebase_range)| {
                        if g.wdist(pos, pad) <= strike_range {
                            // A bomber already in direct strike range can
                            // pillage the pad without needing a ground backup.
                            PAD_RAID_BODIES
                        } else if air_bases.iter().any(|&base| {
                            g.wdist(pos, base) <= rebase_range && g.wdist(base, pad) <= strike_range
                        }) {
                            1
                        } else {
                            0
                        }
                    })
                    .sum();
                (pad, land_bodies + air_bodies)
            })
            .filter(|(_, bodies)| *bodies >= PAD_RAID_BODIES)
            .max_by_key(|(pad, bodies)| (*bodies, Reverse(*pad)))
    }

    /// `launcher-war-raids-without-a-capture`: whether the capture gate lets
    /// the declaration on `target` through for a pad raid, journaled once a
    /// turn. `false` with the gene off.
    pub(crate) fn pad_raid_waives_the_capture(&self, g: &Game, pid: usize, target: usize) -> bool {
        let Some((pad, bodies)) = self.pad_raid_in_reach(g, pid, target) else {
            return false;
        };
        let first = {
            let mut memo = self.pad_raid_waiver_memo.borrow_mut();
            if memo.0 != g.turn {
                memo.0 = g.turn;
                memo.1.clear();
            }
            memo.1.insert(target)
        };
        if first {
            think!(self.journal(), Military, Decision,
                   "Waiving the capture for the war on {}'s pads", g.players[target].civ;
                   "launcher-war-raids-without-a-capture: {} space projects landed and the Exoplanet not launched; {bodies} soldiers of ours stand within {PAD_RAID_REACH} tiles of a Spaceport we have seen, so the war is fought for the pad, not a city",
                   Self::science_denial_stages(g, target);
                   pad);
        }
        true
    }
}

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
        if raids {
            ai.enable_launcher_war_raids_without_a_capture();
        }
        ai
    }

    #[test]
    fn the_gene_ships_off() {
        opt_in_off_in_both_controllers("launcher-war-raids-without-a-capture", |ai| {
            ai.launcher_war_raids_without_a_capture
        });
    }

    /// G192702Z's turn 153: a walled city no corps opens, a pad in reach.
    #[test]
    fn a_pad_in_reach_of_two_soldiers_waives_the_capture() {
        let mut g = racer(&MOON);
        raiders(&mut g, 4);
        assert!(
            seat(true, false).declaration_lacks_a_capture(&g, 0, 1),
            "off: the walls hold the war"
        );
        let ai = seat(true, true);
        assert_eq!(ai.pad_raid_in_reach(&g, 0, 1), Some((PAD, 2)));
        assert!(
            !ai.declaration_lacks_a_capture(&g, 0, 1),
            "on: the pad is the objective"
        );
        assert!(
            !seat(false, true).declaration_lacks_a_capture(&g, 0, 1),
            "the capture gate off holds nothing"
        );
    }

    #[test]
    fn the_waiver_needs_a_decisive_racer_short_of_the_launch() {
        let mut early = racer(&["launch_earth_satellite"]);
        raiders(&mut early, 4);
        let ai = seat(true, true);
        assert_eq!(
            ai.pad_raid_in_reach(&early, 0, 1),
            None,
            "one project is no race"
        );
        assert!(ai.declaration_lacks_a_capture(&early, 0, 1));

        let mut launched = racer(&[
            "launch_earth_satellite",
            "launch_moon_landing",
            "launch_mars_colony",
            "exoplanet_expedition",
        ]);
        raiders(&mut launched, 4);
        assert_eq!(
            ai.pad_raid_in_reach(&launched, 0, 1),
            None,
            "no raid stops a launch"
        );
        assert!(ai.declaration_lacks_a_capture(&launched, 0, 1));
    }

    #[test]
    fn the_waiver_needs_a_seen_pad_and_two_soldiers_in_reach() {
        let ai = seat(true, true);

        let mut far = racer(&MOON);
        raiders(&mut far, super::PAD_RAID_REACH + 1);
        assert_eq!(ai.pad_raid_in_reach(&far, 0, 1), None, "out of reach");
        assert!(ai.declaration_lacks_a_capture(&far, 0, 1));

        let mut alone = racer(&MOON);
        alone.spawn_test_unit("swordsman", 0, (PAD.0 - 4, 8));
        assert_eq!(
            ai.pad_raid_in_reach(&alone, 0, 1),
            None,
            "one body is short"
        );

        let mut unseen = racer(&MOON);
        raiders(&mut unseen, 4);
        unseen.players[0].explored.remove(&PAD);
        assert_eq!(
            ai.pad_raid_in_reach(&unseen, 0, 1),
            None,
            "a pad never seen"
        );

        let mut pillaged = racer(&MOON);
        raiders(&mut pillaged, 4);
        pillaged.map.tiles.get_mut(&PAD).unwrap().pillaged = true;
        assert_eq!(
            ai.pad_raid_in_reach(&pillaged, 0, 1),
            None,
            "the pad already down"
        );
    }

    #[test]
    fn bomber_in_strike_range_waives_capture_for_spaceport_raid() {
        let ai = seat(true, true);
        let mut g = racer(&MOON);
        // Place a bomber within its 10-tile strike range of PAD (16, 8) — no
        // ground soldiers needed when an air bomber reaches the pad directly.
        g.spawn_test_unit("bomber", 0, (8, 8));
        assert_eq!(
            ai.pad_raid_in_reach(&g, 0, 1),
            Some((PAD, super::PAD_RAID_BODIES)),
            "a bomber in direct strike range waives the capture gate"
        );
        assert!(!ai.declaration_lacks_a_capture(&g, 0, 1));
    }
}
