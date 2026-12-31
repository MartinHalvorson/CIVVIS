//! EXPERIMENT: Industrial Zones and Aqueducts are laid out for each other.
//!
//! The league's players found their cities so that two Industrial Zones stand between two
//! Aqueducts: each zone earns 2 points from each, the Craftsmen double them and a coal
//! plant pays them again. Our payback list ([`returns`]) has no Dam in it and counts an
//! Aqueduct by its Housing alone, so at a league table of ten a zone of ours earned 2.3
//! points at turn 80 and 2.9 at turn 100, where players show 5 to 7. Two points more a
//! district, given away, won 17.8 more of 100 games.
//!
//! By the coin `exp_setups`. Where a zone or an Aqueduct goes is chosen as it is ordered, in
//! `Game::exp_setup_item`; here a city builds the Aqueduct or the Dam once that pays.

use super::returns::{cheer, item_return, Return, Works, LEARNING};
use super::ATTACK_MEMORY;
use crate::ai::advanced::{AdvancedAi, StrategicPlan};
use crate::ai::BasicAi;
use crate::game::{Action, Game, Item};
use crate::think;

/// The longest payback, in Online turns.
const PAID_WITHIN: f64 = 30.0;
/// The last turn one is begun: a league game ends near turn 150.
const LAST_START: u32 = 125;
/// Housing short of which one more point still speeds growth.
const TIGHT_HOUSING: f64 = 2.0;

impl AdvancedAi {
    /// The Aqueduct or Dam of `cid` that serves an Industrial Zone, and what it returns.
    fn setup_of(
        g: &Game,
        pid: usize,
        cid: u32,
        family: &str,
        learning: f64,
    ) -> Option<(Item, Return)> {
        let district = BasicAi::civ_district(g, pid, family);
        let (support, pos) = g
            .district_sites(cid, district)
            .into_iter()
            .map(|pos| (g.exp_support_production(pid, pos), pos))
            .filter(|(support, _)| *support > 0.0)
            .max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)))?;
        let item = Item::District { district, pos };
        if !g.can_produce(pid, cid, &item) {
            return None;
        }
        let mut gain = support;
        if g.city_housing_headroom(&g.cities[&cid]) < TIGHT_HOUSING {
            gain += 3.0;
        }
        let amenity = g.rules.districts[district].amenity;
        if amenity > 0.0 {
            gain += cheer(g, cid, amenity, learning);
        }
        let cost = g.item_remaining_cost_for_city(pid, cid, &item).max(1.0);
        Some((item, Return { gain, cost }))
    }

    /// One city a turn, the one whose Aqueduct or Dam pays soonest, idle or over a head that
    /// may wait and that would not pay sooner itself.
    pub(in crate::ai::advanced) fn claim_the_setups(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !g.players[pid].counters.contains_key("exp_setups") || g.turn > LAST_START {
            return;
        }
        let learning = (self.production_first_learning(g, pid)).unwrap_or(LEARNING);
        let mut best: Option<(f64, u32, Item)> = None;
        {
            let _memo = g.query_memo();
            let works = Works::read(g, pid, learning);
            for cid in g.player_city_ids(pid) {
                let city = &g.cities[&cid];
                let hit = city.last_attacked;
                if plan.threatened_city == Some(cid)
                    || (hit > 0 && g.turn.saturating_sub(hit) <= ATTACK_MEMORY)
                {
                    continue;
                }
                let waits = city.queue.first().is_none_or(|head| match head {
                    Item::Project { .. } => true,
                    Item::Unit { unit } if *unit == "settler" => false,
                    Item::District { .. } | Item::Wonder { .. } => false,
                    _ => Self::duel_bargain_may_displace(g, pid, cid, head),
                });
                if !waits {
                    continue;
                }
                let made = g.city_yields(cid).production;
                for family in ["aqueduct", "dam"] {
                    let Some((ours, paid)) = Self::setup_of(g, pid, cid, family, learning) else {
                        continue;
                    };
                    let paid = paid.payback(made);
                    if paid > PAID_WITHIN || best.as_ref().is_some_and(|(least, ..)| *least <= paid)
                    {
                        continue;
                    }
                    let sooner = g.producible_items(pid, cid).into_iter().any(|item| {
                        let same = matches!(&item, Item::District { district, .. }
                            if g.district_family(*district) == family);
                        !same
                            && item_return(g, pid, cid, &item, &works)
                                .is_some_and(|other| other.payback(made) < paid)
                    });
                    if !sooner {
                        best = Some((paid, cid, ours));
                    }
                }
            }
        }
        let Some((paid, city, item)) = best else {
            return;
        };
        let name = g.cities[&city].name.clone();
        let what = Self::plain_item(&item);
        if g.apply(pid, &Action::Produce { city, item }).is_ok() {
            *(g.players[pid].counters)
                .entry("exp_setups_begun".to_string())
                .or_insert(0) += 1;
            think!(self.journal(), Cities, Decision,
                   "{name} starts {what}";
                   "the Industrial Zones beside it pay for it in {paid:.0} turns");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::name::Name;
    use crate::Pos;

    /// A city on grass with one mountain two tiles off, for an Aqueduct between the two.
    fn city_near_a_mountain(coin: bool) -> (Game, u32) {
        let mut g = Game::new_full(1, 24, 16, 43_252_002, 150, 0, false);
        for unit in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(unit);
        }
        g.map.clear_rivers();
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
        }
        let center = (9, 7);
        let peak = (g.wdisk(center, 2).into_iter())
            .find(|pos| g.wdist(center, *pos) == 2)
            .unwrap();
        g.map.tiles.get_mut(&peak).unwrap().terrain = crate::name!("mountain");
        let city = g.found_city_for(0, center, None);
        for tech in ["engineering", "apprenticeship"] {
            g.players[0].techs.insert(Name::new(tech));
        }
        g.cities.get_mut(&city).unwrap().pop = 7;
        for pos in g.wdisk(center, 2) {
            let tile = g.map.tiles.get_mut(&pos).unwrap();
            if tile.owner_city.is_none() {
                tile.owner_city = Some(city);
                g.cities.get_mut(&city).unwrap().owned_tiles.push(pos);
            }
        }
        g.current = 0;
        if coin {
            g.players[0].counters.insert("exp_setups".to_string(), 1);
        }
        (g, city)
    }

    #[test]
    fn a_zone_goes_where_aqueducts_can_join_it_and_the_aqueduct_follows() {
        let (mut g, one) = city_near_a_mountain(true);
        let center = g.cities[&one].pos;
        let offered = g.district_sites(one, crate::name!("aqueduct"));
        assert!(!offered.is_empty());
        for plot in g.nbrs(center) {
            let takes = g.exp_takes_a_support(plot, Some(center));
            assert_eq!(takes, offered.contains(&plot), "{plot:?}");
        }
        let zone = crate::name!("industrial_zone");
        let sites = g.district_sites(one, zone);
        let most = (sites.iter())
            .map(|at| g.exp_supports_beside(0, *at))
            .max()
            .unwrap();
        assert!(most >= 1, "a plot beside an Aqueduct's exists");
        let poor = *(sites.iter())
            .find(|at| g.exp_supports_beside(0, **at) == 0)
            .unwrap();
        let order = |pos| Action::Produce {
            city: one,
            item: Item::District {
                district: zone,
                pos,
            },
        };
        g.apply(0, &order(poor)).unwrap();
        let Some(Item::District { pos, .. }) = g.cities[&one].queue.first().cloned() else {
            panic!("the city builds its zone");
        };
        assert_ne!(pos, poor);
        assert_eq!(g.exp_supports_beside(0, pos), most);
        let (item, paid) = AdvancedAi::setup_of(&g, 0, one, "aqueduct", LEARNING).unwrap();
        assert!(paid.gain >= 4.0, "2 points, doubled by the card: {paid:?}");
        let Item::District { pos: beside, .. } = item else {
            panic!("an Aqueduct");
        };
        assert!(g.nbrs(pos).contains(&beside));
    }

    #[test]
    fn a_hub_goes_where_it_pays_the_campus_too() {
        let (mut g, one) = city_near_a_mountain(false);
        g.players[0].techs.insert(crate::name!("currency"));
        let center = g.cities[&one].pos;
        let hub = crate::name!("commercial_hub");
        let campus = g.nbrs(center)[0];
        let name = crate::name!("campus");
        g.map.tiles.get_mut(&campus).unwrap().district = Some(name);
        (g.cities.get_mut(&one).unwrap().districts).insert(name, campus);
        g.board_written();
        let beside = |at: Pos| g.nbrs(at).contains(&campus) && g.nbrs(at).contains(&center);
        let far = (g.district_sites(one, hub).into_iter())
            .find(|at| !g.nbrs(*at).contains(&campus) && !g.nbrs(*at).contains(&center))
            .unwrap();
        let item = Item::District {
            district: hub,
            pos: far,
        };
        assert_eq!(g.exp_together_item(0, one, &item), None, "only by the coin");
        let mut dealt = g.clone();
        (dealt.players[0].counters).insert("exp_together".to_string(), 1);
        let Some(Item::District { pos, .. }) = dealt.exp_together_item(0, one, &item) else {
            panic!("a plot between the Campus and the City Center pays both");
        };
        assert!(beside(pos), "{pos:?} beside {campus:?} and {center:?}");
    }

    #[test]
    fn without_the_coin_the_order_stands() {
        let zone = crate::name!("industrial_zone");
        let moved = |coin: bool| {
            let (g, city) = city_near_a_mountain(coin);
            (g.district_sites(city, zone).into_iter())
                .filter(|pos| {
                    let item = Item::District {
                        district: zone,
                        pos: *pos,
                    };
                    g.exp_setup_item(0, city, &item).is_some()
                })
                .count()
        };
        assert_eq!(moved(false), 0);
        assert!(moved(true) > 0);
    }
}
