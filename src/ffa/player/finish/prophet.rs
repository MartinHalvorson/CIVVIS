//! Turn a first-religion commitment into an Astrology unlock and one
//! Holy Site. Leave active research, occupied queues and emergencies alone.
use super::super::{Action, Game, Order};
use super::Choice;
use civvis::game::Item;

// Forecast on the same tiles that the opening order can use. Astrology
// and an open production slot are needed only when issuing the order.
pub(super) fn sites(v: &Game, pid: usize, city: u32) -> impl Iterator<Item = (Item, f64)> + '_ {
    let district = v.civ_district_variant(pid, "holy_site");
    let worked = v.city_citizen_plan(city);
    v.district_sites(city, district)
        .into_iter()
        .filter_map(move |pos| {
            let tile = &v.map.tiles[&pos];
            if tile.improvement.is_some()
                || tile.resource.is_some()
                || tile.owner_city != Some(city)
                || !v.player_can_see(pid, pos)
                || worked.worked_tiles.contains(&pos)
            {
                return None;
            }
            let faith = v.district_yields(district, pos).faith;
            (faith >= 3.).then_some((Item::District { district, pos }, faith))
        })
}

impl Choice {
    pub(in crate::ffa::player) fn prophet_order(
        &self,
        v: &Game,
        pid: usize,
        orders: &[Order],
    ) -> Option<Order> {
        if !self.seeking_prophet
            || v.turn > 55
            || !v.effective_victory_conditions().religious
            || !v.great_person_class_earnable(pid, "prophet")
            || v.at_war_with_a_major(pid)
        {
            return None;
        }
        let tech = civvis::name!("astrology");
        if !v.players[pid].techs.contains(&tech) {
            return (v.players[pid].research.is_none()
                && !orders
                    .iter()
                    .any(|o| matches!(o.action, Action::Research { .. }))
                && v.available_techs(pid).contains(&tech))
            .then(|| Order::new(Action::Research { tech }, "prophet_astrology"));
        }
        let cities = v.player_city_ids(pid);
        if orders
            .iter()
            .any(|o| matches!(o.action, Action::Produce { .. }))
            || cities.iter().any(|id| {
                v.city_has_district_or_foundation_family(&v.cities[id], civvis::name!("holy_site"))
            })
        {
            return None;
        }
        let _memo = v.query_memo();
        let mut best = None;
        let mut high = 0.;
        for city in cities {
            let c = &v.cities[&city];
            if !c.queue.is_empty() || c.hp < 185 || c.loyalty < 85. {
                continue;
            }
            for (item, faith) in sites(v, pid, city) {
                if !v.can_produce(pid, city, &item) {
                    continue;
                }
                let cost = (v.item_cost_for_city(pid, city, &item) - c.production).max(1.);
                let rate =
                    v.city_yields(city).production * v.item_prod_mult(pid, city, Some(&item));
                let turns = (cost / rate.max(0.1)).ceil();
                // Value Faith available before the turn-60 reassessment.
                let value = (60. - f64::from(v.turn) - turns) * faith;
                if value > high {
                    high = value;
                    best = Some(Order::new(Action::Produce { city, item }, "prophet_site"));
                }
            }
        }
        best
    }
}
