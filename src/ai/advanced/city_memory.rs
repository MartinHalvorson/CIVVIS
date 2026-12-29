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
//!
//! In civvis-t12-20261220T190321Z the Spy left Norway's Liverpool without
//! finding a Spaceport on turn 129 and searched it again on turn 131.
//! Liverpool at (13, 35) went from board id 74 on turn 127 to 75 on 131.
//! The cities already searched and those known to offer Disrupt Rocketry
//! belong to the whole seat, even when the Spy who visited them is gone.
//!
//! A review of every map keyed by a city or a unit (2026-12-25) found more that
//! outlived the turn and followed nothing: the turn a city last bought a
//! defender, tried its banked work or gave its queue to a claim, the soldiers
//! seen at a frontier city, the pads that offered no operation, the campaign's
//! proven damage and the garrison claims. Each read another city's entry, or
//! none, once the ids moved.

use super::AdvancedAi;
use crate::game::Game;
use std::collections::BTreeMap;

/// Move each entry of `memory` to its key on the new board, and drop the
/// entries whose city or unit is not on it.
fn follow<K: Ord, V>(memory: &mut BTreeMap<K, V>, to: impl Fn(K) -> Option<K>) {
    *memory = std::mem::take(memory)
        .into_iter()
        .filter_map(|(key, value)| to(key).map(|key| (key, value)))
        .collect();
}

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
        let spy_post = |cid| {
            let post = city(cid)?;
            (previous.cities.get(&cid)?.owner == next.cities.get(&post)?.owner).then_some(post)
        };
        self.racer_spy_found_pads = std::mem::take(&mut self.racer_spy_found_pads)
            .into_iter()
            .filter_map(spy_post)
            .collect();
        self.racer_spy_searched = std::mem::take(&mut self.racer_spy_searched)
            .into_iter()
            .filter_map(|(cid, turn)| spy_post(cid).map(|post| (post, turn)))
            .collect();
        self.host_spy_preparations = std::mem::take(&mut self.host_spy_preparations)
            .into_iter()
            .filter_map(|(uid, (cid, ends))| {
                if ends < next.turn {
                    return None;
                }
                let spy_id = *units.get(&uid)?;
                let native = previous.host_unit_facts.get(&uid)?.civ6_id?;
                let post = spy_post(cid)?;
                let agent = next.spies.get(&spy_id)?;
                // A new occupant of either transient id did not gain these
                // sources. Require the same host agent, post and city owner.
                (next.host_unit_facts.get(&spy_id)?.civ6_id == Some(native)
                    && agent.owner == crate::game::MIRRORED_SEAT
                    && agent.captured_by.is_none()
                    && agent.city == Some(post))
                .then_some((spy_id, (post, ends)))
            })
            .collect();
        self.capture_stood_down = std::mem::take(&mut self.capture_stood_down)
            .into_iter()
            .filter_map(|(cid, until)| city(cid).map(|cid| (cid, until)))
            .collect();
        follow(&mut self.threatened_defender_bought, city);
        follow(&mut self.exalted_goddess_guard_bought, city);
        follow(&mut self.science_denial_refused_pads, city);
        follow(&mut self.campaign_city_health_v3, city);
        follow(&mut *self.idle_production_streak, city);
        follow(&mut self.queue_claim_turns, |(cid, claim)| {
            Some((city(cid)?, claim))
        });
        follow(&mut *self.banked_work_tried, |(cid, item)| {
            Some((city(cid)?, item))
        });
        for sightings in [
            &mut self.frontier_watch_sightings,
            &mut self.frontier_massings,
        ] {
            follow(sightings, |(cid, rival)| Some((city(cid)?, rival)));
        }
        for cities in [
            &mut self.campaign_cities_reached,
            &mut self.campaign_cities_pressured_v3,
        ] {
            *cities = cities.iter().filter_map(|cid| city(*cid)).collect();
        }
        self.base.retainers_garrison_claims =
            std::mem::take(&mut self.base.retainers_garrison_claims)
                .into_iter()
                .filter_map(|(cid, uid)| Some((city(cid)?, *units.get(&uid)?)))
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
        });
        ai
    }

    #[cfg(any())]
    fn spy_searches_follow_two_rival_cities_that_exchange_ids() {
        let home = (0, (6, 12));
        let empty = (1, (14, 12));
        let pad = (1, (17, 15));
        let previous = board(&[home, empty, pad], 60);
        let next = board(&[home, pad, empty], 61);
        let old_pad = previous.city_at(pad.1).unwrap();
        let old_empty = previous.city_at(empty.1).unwrap();
        assert_eq!(next.city_at(empty.1), Some(old_pad));
        assert_eq!(next.city_at(pad.1), Some(old_empty));
        let mut ai = AdvancedAi::new();
        ai.racer_spy_found_pads.insert(old_pad);
        ai.racer_spy_searched.insert(old_empty, 59);
        ai.remap_city_memory(&previous, &next, &BTreeMap::new());
        assert_eq!(ai.racer_spy_found_pads, [old_empty].into());
        assert_eq!(ai.racer_spy_searched, [(old_pad, 59)].into());
    }

    #[cfg(any())]
    fn spy_searches_forget_lost_posts_and_keep_the_original_visit_turn() {
        let kept = (1, (14, 12));
        let captured = (1, (17, 15));
        let missing = (1, (23, 12));
        let previous = board(&[kept, captured, missing], 60);
        let next = board(&[kept, (2, captured.1)], 61);
        let mut ai = AdvancedAi::new();
        for cid in previous.cities.keys().copied() {
            ai.racer_spy_searched.insert(cid, 50);
            ai.racer_spy_found_pads.insert(cid);
        }
        ai.remap_city_memory(&previous, &next, &BTreeMap::new());
        let retained = next.city_at(kept.1).unwrap();
        assert_eq!(ai.racer_spy_searched, [(retained, 50)].into());
        assert_eq!(ai.racer_spy_found_pads, [retained].into());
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
    fn a_purchase_a_claim_and_a_sighting_follow_their_city() {
        let (previous, next) = boards();
        let old = previous.city_at((17, 15)).unwrap();
        let new = next.city_at((17, 15)).unwrap();
        let home = previous.city_at((6, 12)).unwrap();
        let mut ai = AdvancedAi::new();
        ai.threatened_defender_bought.insert(old, 58);
        ai.exalted_goddess_guard_bought.insert(old, 57);
        ai.science_denial_refused_pads.insert(old, 56);
        ai.idle_production_streak.insert(old, (60, 2));
        ai.queue_claim_turns.insert((old, "claim"), 55);
        ai.banked_work_tried
            .insert((old, "builder".into()), (54, 30.0));
        ai.frontier_watch_sightings.insert((old, 2), 53);
        ai.frontier_massings.insert((old, 2), 52);
        ai.campaign_city_health_v3.insert(old, (120, 40));
        ai.campaign_cities_reached.insert(old);
        ai.campaign_cities_pressured_v3.insert(old);
        // Soldier 9 holds one city; the soldier at the other is gone.
        ai.base.retainers_garrison_claims = [(old, 9), (home, 8)].into();
        ai.remap_city_memory(&previous, &next, &[(9, 21)].into());
        assert_eq!(ai.threatened_defender_bought, [(new, 58)].into());
        assert_eq!(ai.exalted_goddess_guard_bought, [(new, 57)].into());
        assert_eq!(ai.science_denial_refused_pads, [(new, 56)].into());
        assert_eq!(*ai.idle_production_streak, [(new, (60, 2))].into());
        assert_eq!(ai.queue_claim_turns, [((new, "claim"), 55)].into());
        assert_eq!(
            *ai.banked_work_tried,
            [((new, "builder".to_string()), (54, 30.0))].into()
        );
        assert_eq!(ai.frontier_watch_sightings, [((new, 2), 53)].into());
        assert_eq!(ai.frontier_massings, [((new, 2), 52)].into());
        assert_eq!(ai.campaign_city_health_v3, [(new, (120, 40))].into());
        assert_eq!(ai.campaign_cities_reached, [new].into());
        assert_eq!(ai.campaign_cities_pressured_v3, [new].into());
        assert_eq!(ai.base.retainers_garrison_claims, [(new, 21)].into());
    }

    #[cfg(any())]
    fn a_wait_and_a_spys_order_follow_their_unit() {
        // Units 3 and 4 exchange numbers, and unit 5 is gone.
        let units: BTreeMap<u32, u32> = [(3, 4), (4, 3)].into();
        let mut ai = AdvancedAi::new();
        ai.founding_raider_holds = [(3, ((6, 12), 50)), (5, ((9, 9), 51))].into();
        ai.spy_orders_until = [(4, 70), (5, 71)].into();
        ai.spy_order_turns = [(4, 60), (5, 61)].into();
        ai.remap_unit_memory(&units);
        assert_eq!(ai.founding_raider_holds, [(4, ((6, 12), 50))].into());
        assert_eq!(ai.spy_orders_until, [(3, 70)].into());
        assert_eq!(ai.spy_order_turns, [(3, 60)].into());
    }
}
