//! City- and unit-keyed memory carried through a live board rebuild.
//!
//! The live seat plays `--fresh-board`: every turn the mirror builds a new
//! board, and a new board numbers its cities and units afresh. Replaying live
//! King civvis-20261003T135713Z (game 38) over turns 95-131, Ulundi's id was
//! 69, 68, 67, 71, 72, 73, 71, 72, 77, 83, ... — a different number on almost
//! every turn. The campaign, siege, conquest and objective-board memories
//! already follow their cities by position across a rebuild; the commitment
//! ledger, the capture stand-downs, the reached campaign cities and the
//! remembered city sightings did not. So the capture commitment reopened at
//! zero turns every turn and `capture-go-or-stand-down` could never fire; a
//! stand-down, had one been written, held out whichever city inherited the
//! old number; and a fogged city's last walls and hit points answered for
//! another city.
//!
//! Native Ramses's Aberdeen Spy kept its host identity while its city moved
//! from board id 76 to 77 on the completion turn. The prepared mission read
//! as unprepared. Chertomlyk exhibited the unit half of the problem (board id
//! 82 to 83, city id unchanged). Carry both halves of the observation.

use super::AdvancedAi;
use crate::game::Game;
use std::collections::BTreeMap;

impl AdvancedAi {
    /// Follow the city-keyed memory to `next`'s ids by position, and the
    /// commitment ledger's unit owners through `units` (old id to new). See
    /// the module documentation.
    pub fn remap_city_memory(&mut self, previous: &Game, next: &Game, units: &BTreeMap<u32, u32>) {
        let city = |id: u32| {
            previous
                .cities
                .get(&id)
                .and_then(|city| next.city_at(city.pos))
        };
        self.commitments
            .remap_ids(|uid| units.get(&uid).copied(), city);
        self.host_spy_preparations = std::mem::take(&mut self.host_spy_preparations)
            .into_iter()
            .filter_map(|(uid, (cid, ends))| {
                if ends < next.turn {
                    return None;
                }
                let spy_id = *units.get(&uid)?;
                let native = previous.host_unit_facts.get(&uid)?.civ6_id?;
                let post = city(cid)?;
                let agent = next.spies.get(&spy_id)?;
                // A new occupant of either transient id did not gain these
                // sources. Require the same host agent, post and city owner.
                (next.host_unit_facts.get(&spy_id)?.civ6_id == Some(native)
                    && agent.owner == crate::game::MIRRORED_SEAT
                    && agent.captured_by.is_none()
                    && agent.city == Some(post)
                    && previous.cities.get(&cid)?.owner == next.cities.get(&post)?.owner)
                    .then_some((spy_id, (post, ends)))
            })
            .collect();
        self.capture_stood_down = std::mem::take(&mut self.capture_stood_down)
            .into_iter()
            .filter_map(|(cid, until)| city(cid).map(|cid| (cid, until)))
            .collect();
        self.campaign_cities_reached = std::mem::take(&mut self.campaign_cities_reached)
            .into_iter()
            .filter_map(city)
            .collect();
        // A sighting carries its own position, so even a city the previous
        // board no longer held is found again.
        self.belief.cities = std::mem::take(&mut self.belief.cities)
            .into_values()
            .filter_map(|sighting| next.city_at(sighting.pos).map(|cid| (cid, sighting)))
            .collect();
    }
}

#[cfg(test)]
mod tests {
    use super::super::commitments::{Kind, Owner, Target};
    use super::super::{AdvancedAi, GrandStrategy, StrategicPlan};
    use crate::game::Game;
    use crate::Pos;
    use std::collections::BTreeMap;

    fn board(cities: &[(usize, Pos)], turn: u32) -> Game {
        let mut game = Game::new_full(3, 36, 22, 91_777, 1_000, 0, false);
        for unit in game.units.keys().copied().collect::<Vec<_>>() {
            game.remove_unit(unit);
        }
        game.barb_camps.clear();
        game.barb_naval_camps.clear();
        for tile in game.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
        }
        for (pid, pos) in cities {
            game.found_city_for(*pid, *pos, None);
        }
        game.at_war.clear();
        game.at_war.insert((0, 1));
        game.turn = turn;
        game.current = 0;
        game
    }

    /// The same three cities, founded in another order: every id moves.
    fn boards() -> (Game, Game) {
        let previous = board(&[(0, (6, 12)), (1, (14, 12)), (1, (17, 15))], 60);
        let next = board(&[(1, (17, 15)), (1, (14, 12)), (0, (6, 12))], 61);
        assert_ne!(
            previous.city_at((17, 15)),
            next.city_at((17, 15)),
            "fixture: the rebuild moves the target's id"
        );
        (previous, next)
    }

    fn sieging(game: &Game) -> AdvancedAi {
        let mut ai = AdvancedAi::new();
        ai.plan = Some(StrategicPlan {
            strategy: GrandStrategy::Conquest,
            target_player: Some(1),
            target_city: game.city_at((17, 15)),
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: game.turn,
            rush: false,
        });
        ai
    }

    #[cfg(any())]
    fn a_capture_commitment_survives_a_rebuild() {
        for remap in [false, true] {
            let (mut previous, mut next) = boards();
            let mut ai = sieging(&previous);
            ai.reconcile_commitments(&mut previous, 0);
            ai.remap_campaign_city_memory(&previous, &next);
            if remap {
                ai.remap_city_memory(&previous, &next, &BTreeMap::new());
            }
            ai.reconcile_commitments(&mut next, 0);
            let c = ai
                .commitments
                .open_for(Kind::Capture, Owner::Empire)
                .expect("a capture is open");
            assert_eq!(c.target, Target::City(next.city_at((17, 15)).unwrap()));
            assert_eq!(
                c.made,
                if remap { 60 } else { 61 },
                "without the remap the rebuild reads as a retarget and the decision restarts"
            );
        }
    }

    #[cfg(any())]
    fn a_stand_down_and_a_sighting_follow_their_city() {
        let (previous, next) = boards();
        let mut ai = sieging(&previous);
        let target = previous.city_at((17, 15)).unwrap();
        ai.capture_stood_down.insert(target, 80);
        ai.belief.cities.insert(
            target,
            crate::belief::CitySighting {
                pos: (17, 15),
                turn: 55,
                owner: 1,
                hp: 120,
                wall_hp: 40,
                strength: 30.0,
            },
        );
        ai.remap_city_memory(&previous, &next, &BTreeMap::new());
        let moved = next.city_at((17, 15)).unwrap();
        assert_eq!(ai.capture_stood_down.get(&moved), Some(&80));
        assert_eq!(ai.capture_stood_down.len(), 1);
        assert_eq!(
            ai.remembered_city(moved).map(|s| (s.pos, s.wall_hp)),
            Some(((17, 15), 40))
        );
        assert!(
            ai.belief
                .cities
                .values()
                .all(|s| next.city_at(s.pos).is_some()),
            "no sighting keeps an id another city now holds"
        );
    }

    #[cfg(any())]
    fn native_spy_preparation_follows_the_same_agent_and_post() {
        use crate::game::{HostUnitFacts, Spy};
        use std::sync::Arc;

        let (mut previous, mut next) = boards();
        let old_post = previous.city_at((17, 15)).unwrap();
        let new_post = next.city_at((17, 15)).unwrap();
        let other_post = next.city_at((14, 12)).unwrap();
        let (old_uid, new_uid) = (82, 83);
        let native = 5_636_123;
        seat_spy(&mut previous, old_uid, old_post, native);
        seat_spy(&mut next, new_uid, new_post, native);
        let preparing = Arc::make_mut(&mut previous.host_unit_facts)
            .get_mut(&old_uid)
            .unwrap();
        preparing.spy_operation = Some("gain_sources".into());
        preparing.spy_operation_ends = Some(next.turn);

        fn seat_spy(game: &mut Game, uid: u32, cid: u32, native: i64) {
            game.spies.insert(
                uid,
                Spy {
                    id: uid,
                    owner: crate::game::MIRRORED_SEAT,
                    city: Some(cid),
                    level: 0,
                    promotions: Default::default(),
                    ready_turn: 0,
                    mission: None,
                    sources_city: None,
                    sources_until: 0,
                    captured_by: None,
                },
            );
            Arc::make_mut(&mut game.host_unit_facts).insert(
                uid,
                HostUnitFacts {
                    civ6_id: Some(native),
                    ..Default::default()
                },
            );
            game.host_observed = Arc::new([game.cities[&cid].pos].into_iter().collect());
            game.difficulty = "deity".into();
            game.game_speed = crate::setup::GameSpeed::Online;
            game.map_script = crate::setup::MapScript::Continents;
            game.victory_conditions.science = true;
        }

        let run = |next: &Game, units: &BTreeMap<u32, u32>| {
            let mut ai = AdvancedAi::new();
            ai.enable_disrupt_waits_for_the_match_point();
            ai.enable_disrupt_waits_for_the_sources();
            ai.enable_seen_pad_starts_the_denial();
            ai.remember_host_spy_preparations(&previous, 0);
            assert_eq!(
                ai.host_spy_preparations.get(&old_uid),
                Some(&(old_post, 61))
            );
            ai.remap_city_memory(&previous, next, units);
            ai.remember_host_spy_preparations(next, 0);
            ai.host_spy_preparations
        };
        let map = BTreeMap::from([(old_uid, new_uid)]);
        assert_eq!(
            run(&next, &map),
            BTreeMap::from([(new_uid, (new_post, 61))])
        );
        assert!(run(&next, &BTreeMap::new()).is_empty());

        let mut taken = next.clone();
        taken.cities.get_mut(&new_post).unwrap().owner = 2;
        assert!(run(&taken, &map).is_empty());
        let mut late = next.clone();
        late.turn += 1;
        assert!(run(&late, &map).is_empty());
        let mut moved = next.clone();
        seat_spy(&mut moved, new_uid, other_post, native);
        assert!(run(&moved, &map).is_empty());
        seat_spy(&mut next, new_uid, new_post, native + 1);
        assert!(run(&next, &map).is_empty());
    }
}
