//! One short native opening Campus in a screened secondary city before a fresh Monument.

use super::*;

const FIRST_TURN: u32 = 28;
const LAST_TURN: u32 = 52;
const MIN_CITIES: usize = 4;
const SCIENCE_GAP: f64 = 2.0;
const MAX_BUILD_TURNS: f64 = 8.0;
#[allow(non_snake_case)]
#[inline(always)]
fn MIN_LOYALTY_DURING_BUILD() -> f64 { crate::ai::knobs::f(1031, 90.0) }
#[allow(non_snake_case)]
#[inline(always)]
fn MAX_LOYALTY_LOSS_PER_TURN() -> f64 { crate::ai::knobs::f(982, 1.0) }
#[allow(non_snake_case)]
#[inline(always)]
fn SCREEN_RADIUS() -> i32 { crate::ai::knobs::i(1523, 2) }
#[allow(non_snake_case)]
#[inline(always)]
fn WATCH_RADIUS() -> i32 { crate::ai::knobs::i(1856, 5) }

#[derive(Default)]
pub(super) struct ScreenedCampusOpening {
    idle: Vec<u32>,
    active: Option<(u32, Item)>,
}

impl AdvancedAi {
    fn screened_campus_opening_context(&self, g: &Game, pid: usize, plan: &StrategicPlan) -> bool {
        let v = &g.victory_conditions;
        if pid != crate::game::MIRRORED_SEAT
            || g.host_observed.is_empty()
            || g.difficulty != "deity"
            || g.map_script != crate::setup::MapScript::Pangaea
            || g.game_speed != crate::setup::GameSpeed::Online
            || !v.domination
            || !v.score
            || v.science
            || v.culture
            || v.religious
            || v.diplomatic
            || !self.conquest_or_score_seat(g)
            || plan.strategy == GrandStrategy::Recovery
            || !(FIRST_TURN..=LAST_TURN).contains(&g.turn)
            || crate::mirror::modeled_major_player_count(g) != 3
            || g.player_city_ids(pid).len() < MIN_CITIES
            || g.active_routes(pid) <= 0
        {
            return false;
        }
        let ours = Self::seat_science_per_turn(g, pid);
        if !ours.is_finite() || ours <= 0.0 {
            return false;
        }
        let mut lagging = false;
        for rival in &g.players {
            if rival.id == pid || !rival.alive || !rival.is_major() || g.same_team(pid, rival.id) {
                continue;
            }
            if g.is_at_war(pid, rival.id) {
                return false;
            }
            if g.has_met(pid, rival.id) && g.observed_yield_adjustments.contains_key(&rival.id) {
                let theirs = Self::seat_science_per_turn(g, rival.id);
                lagging |= theirs.is_finite() && theirs >= SCIENCE_GAP * ours;
            }
        }
        lagging
    }

    fn screened_campus_city(&self, g: &Game, pid: usize, cid: u32, plan: &StrategicPlan) -> bool {
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        if city.owner != pid
            || city.original_owner != pid
            || city.is_capital
            || city.pop < 3
            || city.hp < 180
            || plan.threatened_city == Some(cid)
            || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
            || Self::early_settler_raider_near(g, pid, city.pos)
            || Self::capital_watch_seen(g, pid, city.pos, WATCH_RADIUS())
                .any(|u| g.host_observed.contains(&u.pos) && !g.is_embarked(u))
        {
            return false;
        }
        g.units
            .values()
            .filter(|u| {
                if u.owner != pid || u.hp < 60 || u.linked_to.is_some() || g.is_embarked(u) {
                    return false;
                }
                let s = &g.rules.units[u.kind];
                s.class == "military"
                    && !s.siege
                    && s.promotion_class != "recon"
                    && s.domain.as_deref().is_none_or(|d| d == "land")
                    && s.ranged_attack_strength() >= 25.0
                    && g.wdist_capped(city.pos, u.pos, SCREEN_RADIUS()) <= SCREEN_RADIUS()
            })
            .take(2)
            .count()
            == 2
    }

    fn screened_campus_loyalty(g: &Game, cid: u32, turns: f64) -> Option<f64> {
        let city = g.cities.get(&cid)?;
        let rate = *g.observed_city_loyalty_per_turn.get(&cid)?;
        let low = city.loyalty + rate.min(0.0) * turns.ceil();
        (rate.is_finite() && rate >= -MAX_LOYALTY_LOSS_PER_TURN() && low >= MIN_LOYALTY_DURING_BUILD())
            .then_some(low)
    }

    fn screened_campus_exists(g: &Game, pid: usize) -> bool {
        let family = crate::name!("campus");
        g.player_city_ids(pid).into_iter().any(|cid| {
            let city = &g.cities[&cid];
            g.city_has_district_family(city, family)
                || city.queue.iter().any(|item| {
                    matches!(item, Item::District {district,..} if g.district_family(*district)==family)
                })
                || city.owned_tiles.iter().any(|&pos| {
                    g.map
                        .get(pos)
                        .and_then(|t| t.district_foundation.as_ref())
                        .is_some_and(|d| g.district_family(d.district) == family)
                })
        })
    }

    /// Remember the head before ordinary writers. A first Campus can only
    /// take over a new, unpaid Monument from a truly empty queue. On later
    /// replans remember the exact Campus already observed as the head.
    pub(super) fn observe_screened_first_campus(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> ScreenedCampusOpening {
        if !self.screened_campus_opening_context(g, pid, plan) {
            return ScreenedCampusOpening::default();
        }
        let mut o = ScreenedCampusOpening::default();
        let cities = g.player_city_ids(pid);
        if !Self::screened_campus_exists(g, pid) {
            o.idle = cities
                .into_iter()
                .filter(|cid| g.cities[cid].queue.is_empty())
                .filter(|&cid| self.screened_campus_city(g, pid, cid, plan))
                .collect();
        } else if !cities
            .iter()
            .any(|cid| g.city_has_district_family(&g.cities[cid], crate::name!("campus")))
        {
            o.active = cities.into_iter().find_map(|cid| {
                let item @ Item::District { district, .. } = g.cities[&cid].queue.first()? else {
                    return None;
                };
                (g.district_family(*district) == "campus"
                    && self.screened_campus_city(g, pid, cid, plan))
                .then(|| (cid, item.clone()))
            });
        }
        o
    }

    /// In the Hungary loss, Guayaquil's t46 idle city queued a Monument
    /// despite an eight-turn native Campus quote. It had two healthy Archers
    /// and no nearby visible non-recon major soldier. Its original 98
    /// Loyalty would still project above 90 at the quoted finish. Bogotá's
    /// Campus actually stood at t57, by which point the rival made over
    /// three times our Science. Preserve the original Settler, all military,
    /// the trade network, and invested work.
    pub(super) fn claim_screened_first_campus(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        opening: ScreenedCampusOpening,
    ) {
        let eligible = |g: &Game, cid: u32, campus: &Item| -> Option<(f64, f64)> {
            if !self.screened_campus_city(g, pid, cid, plan) {
                return None;
            }
            let head = g.cities[&cid].queue.first()?;
            if !matches!(head, Item::Building { building }
                if g.building_is_family(*building, crate::name!("monument")))
                || g.item_invested_production(cid, head) > 0.0
            {
                return None;
            }
            let turns = g.host_production_turns(cid, campus)?;
            if !turns.is_finite() || turns <= 0.0 || turns > MAX_BUILD_TURNS {
                return None;
            }
            Some((turns, Self::screened_campus_loyalty(g, cid, turns)?))
        };

        let choice = if let Some((cid, campus)) = opening.active {
            eligible(g, cid, &campus).map(|(turns, loyalty)| (cid, campus, turns, loyalty))
        } else if opening.idle.is_empty() || Self::screened_campus_exists(g, pid) {
            None
        } else {
            opening
                .idle
                .into_iter()
                .filter_map(|cid| {
                    let campus =
                        BasicAi::first_campus_item_with_budget(g, pid, cid, MAX_BUILD_TURNS)?;
                    let (turns, loyalty) = eligible(g, cid, &campus)?;
                    Some((cid, campus, turns, loyalty))
                })
                .min_by(|a, b| {
                    a.2.total_cmp(&b.2)
                        .then(b.3.total_cmp(&a.3))
                        .then(a.0.cmp(&b.0))
                })
        };
        if let Some((city, item, turns, loyalty)) = choice {
            if g.apply(pid, &Action::Produce { city, item }).is_ok() {
                think!(self.journal(), Economy, Decision,
                       "{} uses its screened opening for the first Campus", g.cities[&city].name;
                       "native-screened-first-campus: {turns:.0} host-quoted turns ahead of a fresh Monument; two healthy local shooters, {loyalty:.1} Loyalty projected at completion");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{HostMenuEntry, TradeRoute, VictoryConditions};
    use crate::rules::Yields;
    use std::sync::Arc;

    const HOME: Pos = (16, 8);

    fn opening() -> (Game, AdvancedAi, StrategicPlan, u32, Item) {
        let mut g = Game::new_full(3, 44, 28, 95_344, 250, 0, false);
        g.units.clear();
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.hills = true;
            tile.feature = None;
            tile.resource = None;
        }
        let capital = g.found_city_for(0, (9, 8), None);
        let rear = g.found_city_for(0, HOME, None);
        g.found_city_for(0, (13, 14), None);
        g.found_city_for(0, (22, 14), None);
        g.found_city_for(1, (26, 8), None);
        g.found_city_for(2, (33, 14), None);
        g.turn = 46;
        g.game_speed = crate::setup::GameSpeed::Online;
        g.map_script = crate::setup::MapScript::Pangaea;
        g.difficulty = "deity".to_string();
        g.victory_conditions = VictoryConditions::parse("domination,score").unwrap();
        g.host_observed = Arc::new(g.wdisk(HOME, 6).into_iter().collect());
        g.players[0].met.insert(1);
        g.players[1].met.insert(0);
        g.players[0]
            .techs
            .extend([crate::name!("pottery"), crate::name!("writing")]);
        g.spawn_test_unit("archer", 0, HOME);
        g.spawn_test_unit("archer", 0, (16, 10));
        g.routes.push(TradeRoute {
            origin: capital,
            dest: rear,
            owner: 0,
            ends: 70,
        });
        Arc::make_mut(&mut g.observed_yield_adjustments).insert(
            1,
            Yields {
                science: 80.0,
                ..Yields::default()
            },
        );
        Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
            rear,
            Yields {
                production: 18.0,
                ..Yields::default()
            },
        );
        Arc::make_mut(&mut g.observed_city_loyalty_per_turn).insert(rear, -0.89);
        let city = g.cities.get_mut(&rear).unwrap();
        city.pop = 4;
        city.loyalty = 98.2;
        let campus = BasicAi::first_campus_item_with_budget(&g, 0, rear, MAX_BUILD_TURNS).unwrap();
        Arc::make_mut(&mut g.host_buildable)
            .entry(rear)
            .or_default()
            .insert(
                Game::production_block_key(&campus),
                HostMenuEntry {
                    cost: Some(53.0),
                    turns: Some(8.0),
                },
            );
        let ai = AdvancedAi::targeting(VictoryTarget::Domination);
        let plan = StrategicPlan {
            strategy: GrandStrategy::Expansion,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: g.turn,
        };
        (g, ai, plan, rear, campus)
    }

    fn monument() -> Item {
        Item::Building {
            building: crate::name!("monument"),
        }
    }

    #[test]
    fn a_screened_secondary_city_uses_the_fresh_monument_window() {
        let (mut g, ai, plan, cid, campus) = opening();
        let seen = ai.observe_screened_first_campus(&g, 0, &plan);
        assert_eq!(seen.idle, vec![cid]);
        let c = g.cities.get_mut(&cid).unwrap();
        c.queue = vec![monument()];
        c.production = 0.0;
        ai.claim_screened_first_campus(&mut g, 0, &plan, seen);
        assert_eq!(g.cities[&cid].queue.first(), Some(&campus));
    }

    #[test]
    fn the_screen_does_not_claim_paid_queues_settlers_or_defenders() {
        let (base, ai, plan, cid, _) = opening();
        for (item, paid) in [
            (
                Item::Unit {
                    unit: crate::name!("settler"),
                },
                45.0,
            ),
            (
                Item::Unit {
                    unit: crate::name!("archer"),
                },
                0.0,
            ),
            (monument(), 18.0),
        ] {
            let mut g = base.clone();
            let seen = ai.observe_screened_first_campus(&g, 0, &plan);
            let city = g.cities.get_mut(&cid).unwrap();
            city.queue = vec![item.clone()];
            city.production = paid;
            ai.claim_screened_first_campus(&mut g, 0, &plan, seen);
            assert_eq!(g.cities[&cid].queue.first(), Some(&item));
            assert_eq!(g.cities[&cid].production, paid);
        }
    }

    #[test]
    fn a_screening_archer_that_leaves_before_the_claim_blocks_the_campus() {
        let (mut g, ai, plan, cid, _) = opening();
        let seen = ai.observe_screened_first_campus(&g, 0, &plan);
        assert_eq!(seen.idle, vec![cid]);
        let guard = g.player_unit_ids(0)[0];
        g.units.get_mut(&guard).unwrap().pos = (20, 8);
        g.cities.get_mut(&cid).unwrap().queue = vec![monument()];
        ai.claim_screened_first_campus(&mut g, 0, &plan, seen);
        assert_eq!(g.cities[&cid].queue.first(), Some(&monument()));
    }

    #[test]
    fn no_campus_when_local_safety_loyalty_or_host_quote_changes() {
        let (base, ai, plan, cid, _) = opening();
        for case in 0..5 {
            let mut g = base.clone();
            match case {
                0 => {
                    g.spawn_test_unit("trebuchet", 1, (19, 8));
                }
                1 => {
                    Arc::make_mut(&mut g.observed_city_loyalty_per_turn).insert(cid, -3.0);
                }
                2 => g.host_buildable = Arc::default(),
                3 => {
                    g.at_war.insert((0, 1));
                }
                4 => {
                    let guard = g.player_unit_ids(0)[0];
                    g.units.get_mut(&guard).unwrap().hp = 45;
                }
                _ => unreachable!(),
            }
            let seen = ai.observe_screened_first_campus(&g, 0, &plan);
            g.cities.get_mut(&cid).unwrap().queue = vec![monument()];
            ai.claim_screened_first_campus(&mut g, 0, &plan, seen);
            assert_eq!(g.cities[&cid].queue.first(), Some(&monument()), "{case}");
        }
    }
}
