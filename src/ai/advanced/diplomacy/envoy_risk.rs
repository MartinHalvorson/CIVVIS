//! Keep the live seat's envoys when a visible city-state may no longer pay.
//!
//! Series 5 Game 3, turn 70. A Scout was two tiles from Caguana, with no
//! outer defenses left and 46 damage to the city. The seat sent both envoys
//! against four. Caguana disappeared from that seat's reports four turns later.

use super::*;

/// Only the mirrored player's current host report establishes sight. A
/// reconstructed Scout radius or a proposed takeover is insufficient.
pub(super) fn exposed(g: &Game, pid: usize, budget: Option<usize>) -> Vec<usize> {
    if pid != crate::game::MIRRORED_SEAT
        || budget.unwrap_or(0) == 0
        || g.players[pid].envoys_free <= 0
        || g.host_observed.is_empty()
    {
        return Vec::new();
    }
    g.players
        .iter()
        .filter(|minor| minor.is_city_state() && g.can_send_envoy(pid, minor.id))
        .filter_map(|minor| {
            let cities = g.player_city_ids(minor.id);
            let [id] = cities.as_slice() else {
                return None;
            };
            let city = &g.cities[id];
            // A scratch can disappear with one turn of normal healing.
            (g.host_observed.contains(&city.pos) && city.wall_hp <= 0 && city.hp < CITY_MAX_HP - 20)
                .then_some(minor.id)
        })
        .collect()
}

/// A new Suzerain can change a war immediately. Keep defenses and takeovers,
/// counting the actual delegation (including first-envoy and policy bonuses).
pub(super) fn can_protect(
    g: &Game,
    pid: usize,
    minor: usize,
    rival: i64,
    placements: usize,
) -> bool {
    if g.suzerain_of(minor) == Some(pid) {
        return true;
    }
    let pool = g.players[pid]
        .envoys_free
        .min(i64::try_from(placements).unwrap_or(i64::MAX));
    g.envoy_investment_options_within(pid, minor, pool)
        .into_iter()
        .any(|(_, count, _)| count >= 3 && count > rival)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn siege() -> (Game, usize, u32, u32) {
        let mut g = Game::new_full(2, 40, 26, 379_301, 500, 2, false);
        for player in 0..g.players.len() {
            g.players[player].met.clear();
        }
        let minor = g.players.iter().find(|p| p.is_city_state()).unwrap().id;
        let city = g.player_city_ids(minor)[0];
        let center = g.cities[&city].pos;
        g.record_contact(0, 1);
        g.record_contact(0, minor);
        g.record_contact(1, minor);
        g.players[0].envoys.clear();
        g.players[1].envoys = vec![(minor, 4)];
        g.players[0].envoys_free = 2;
        for id in g.player_unit_ids(0) {
            g.remove_unit(id);
        }
        let pos = g
            .map
            .tiles
            .iter()
            .find_map(|(&pos, tile)| {
                (g.wdist(pos, center) == 1 && g.rules.is_passable(tile) && !g.rules.is_water(tile))
                    .then_some(pos)
            })
            .unwrap();
        let scout = g.spawn_unit("scout", 0, pos);
        g.host_observed = std::sync::Arc::new([center].into());
        let target = g.cities.get_mut(&city).unwrap();
        target.wall_hp = 0;
        target.hp = CITY_MAX_HP - 46;
        (g, minor, city, scout)
    }

    fn send(g: &mut Game, budget: usize) {
        let mut ai = AdvancedAi::new();
        ai.set_envoy_order_budget(Some(budget));
        ai.advanced_envoys(g, 0, GrandStrategy::Culture, None);
    }

    #[test]
    fn keeps_two_envoys_when_the_scout_sees_a_breach_and_four_rival_envoys() {
        let (mut g, minor, city, _) = siege();
        assert!(g.player_can_see(0, g.cities[&city].pos));
        assert!(g.can_send_envoy(0, minor));
        assert_eq!(exposed(&g, 0, Some(2)), [minor]);
        send(&mut g, 2);
        assert_eq!(g.players[0].envoys_free, 2);
        assert_eq!(g.envoys_at(0, minor), 0);
        g.cities.get_mut(&city).unwrap().hp = CITY_MAX_HP;
        send(&mut g, 2);
        assert_eq!(g.envoys_at(0, minor), 2);
    }

    #[test]
    fn redirects_both_envoys_to_finish_the_other_takeover() {
        let (mut g, minor, _, _) = siege();
        let other = g
            .players
            .iter()
            .find(|p| p.is_city_state() && p.id != minor)
            .unwrap()
            .id;
        g.record_contact(0, other);
        g.record_contact(1, other);
        // Replace any first-contact envoy with the turn's actual totals.
        g.players[0].envoys = vec![(other, 4)];
        g.players[1].envoys = vec![(minor, 4), (other, 5)];
        assert_eq!(g.envoys_at(0, other), 4);
        assert_eq!(g.envoys_at(1, other), 5);
        assert_eq!(g.suzerain_of(other), Some(1));
        send(&mut g, 2);
        assert_eq!(g.envoys_at(0, minor), 0);
        assert_eq!(g.envoys_at(0, other), 6);
        assert_eq!(g.suzerain_of(other), Some(0));
    }

    #[test]
    fn cannot_read_a_remembered_city_through_fog() {
        let (mut g, minor, city, scout) = siege();
        // Even if our own geometry gives the Scout sight, the host didn't.
        g.host_observed = std::sync::Arc::new([g.units[&scout].pos].into());
        assert!(g.player_can_see(0, g.cities[&city].pos));
        assert!(exposed(&g, 0, Some(2)).is_empty());
        g.remove_unit(scout);
        g.host_observed = Default::default();
        assert!(!g.player_can_see(0, g.cities[&city].pos));
        assert!(exposed(&g, 0, Some(2)).is_empty());
        send(&mut g, 2);
        assert_eq!(g.envoys_at(0, minor), 2);
    }

    #[test]
    fn leaves_ordinary_investments_and_untouched_walls_alone() {
        let (mut g, _, city, _) = siege();
        assert!(exposed(&g, 0, None).is_empty());
        assert!(exposed(&g, 0, Some(0)).is_empty());
        g.players[1].envoys_free = 2;
        assert!(g.can_send_envoy(1, g.cities[&city].owner));
        assert!(exposed(&g, 1, Some(2)).is_empty());
        g.cities.get_mut(&city).unwrap().wall_hp = 1;
        assert!(exposed(&g, 0, Some(2)).is_empty());
        g.cities.get_mut(&city).unwrap().wall_hp = 0;
        g.cities.get_mut(&city).unwrap().hp = CITY_MAX_HP - 20;
        assert!(exposed(&g, 0, Some(2)).is_empty());
    }

    #[test]
    fn preserves_a_takeover_only_within_the_remaining_host_budget() {
        let (mut g, minor, _, _) = siege();
        g.players[0].envoys = vec![(minor, 3)];
        assert!(!can_protect(&g, 0, minor, 4, 1));
        assert!(can_protect(&g, 0, minor, 4, 2));
        send(&mut g, 2);
        assert_eq!(g.suzerain_of(minor), Some(0));
        g.players[0].envoys_free = 1;
        assert!(can_protect(&g, 0, minor, 4, 1));
    }
}
