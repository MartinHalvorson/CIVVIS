use super::super::tests::{fresh, mountain, peace_field};
use super::*;

struct Race {
    g: Game,
    ai: AdvancedAi,
    scout: u32,
    settler: u32,
    site: Pos,
    hill: Pos,
    border: Pos,
}

fn race() -> Race {
    let (mut g, site) = peace_field(33);
    g.map.clear_rivers();
    let (q, r) = site;
    let hill = (q + 1, r - 1);
    let border = (q + 3, r - 3);
    mountain(&mut g, (q + 1, r - 2));
    g.map.tiles.get_mut(&hill).unwrap().hills = true;
    g.unseen_major_borders.insert(border);
    let scout = g.spawn_test_unit("scout", 0, (q, r - 1));
    let settler = g.spawn_test_unit("settler", 0, (q - 2, r + 2));
    fresh(&mut g, scout);
    let mut ai = AdvancedAi::new();
    ai.enable_pass_picket_2();
    ai.settler_targets.insert(settler, site);
    ai.settler_walk_started.insert(settler, g.turn);
    ai.recon_disruption_plan(&g, 0);
    ai.recon_disruption.pickets.clear();
    Race {
        g,
        ai,
        scout,
        settler,
        site,
        hill,
        border,
    }
}

impl Race {
    fn step(&mut self) -> Option<bool> {
        self.ai.scout_pass_step(&mut self.g, 0, self.scout)
    }
}

#[cfg(any())]
fn a_scout_covers_the_approach_before_a_rival_settler_is_in_sight() {
    let mut r = race();
    assert_eq!(r.step(), Some(true));
    assert_eq!(r.g.units[&r.scout].pos, r.hill);
    assert!(r.g.unit_visible_tiles(r.scout).contains(&r.border));
    assert_eq!(r.ai.settler_targets[&r.settler], r.site);
    let rival =
        r.g.spawn_test_unit("settler", 1, (r.hill.0 + 1, r.hill.1 - 1));
    fresh(&mut r.g, rival);
    assert!(r.g.path_to(rival, r.hill).is_none());
    assert!(!r.g.is_at_war(0, 1));
    r.g.remove_unit(rival);
    // No rival to chase. Hold for the approaching column and leave
    // even if the Settler never arrives.
    for turn in 1..=3 {
        r.g.turn += 1;
        fresh(&mut r.g, r.scout);
        r.ai.recon_disruption_plan(&r.g, 0);
        r.ai.recon_disruption.pickets.clear();
        assert_eq!(r.step(), (turn < 3).then_some(false));
    }
}

#[cfg(any())]
fn controlling_the_hill_changes_which_of_two_conflicting_cities_can_be_founded() {
    use crate::game::Action;
    for watch in [false, true] {
        let mut r = race();
        r.ai.pass_picket_2 = watch;
        assert_eq!(r.step(), watch.then_some(true));
        // The rival appears after the Scout has spent its opportunity to
        // cover the hill. Both Settlers need their next turn to found.
        let g = &mut r.g;
        let rival = g.spawn_test_unit("settler", 1, (r.hill.0 + 1, r.hill.1 - 1));
        fresh(g, rival);
        g.current = 1;
        let enter = Action::MoveTo {
            unit: rival,
            to: r.hill,
        };
        assert_eq!(g.apply(1, &enter).is_ok(), !watch);
        g.turn += 1;
        g.current = 0;
        fresh(g, r.settler);
        g.apply(
            0,
            &Action::MoveTo {
                unit: r.settler,
                to: r.site,
            },
        )
        .unwrap();
        assert_eq!(g.units[&r.settler].pos, r.site);
        g.current = 1;
        fresh(g, rival);
        if !watch {
            g.apply(1, &Action::FoundCity { unit: rival }).unwrap();
        }
        g.turn += 1;
        g.current = 0;
        fresh(g, r.settler);
        assert_eq!(
            g.apply(0, &Action::FoundCity { unit: r.settler }).is_ok(),
            watch
        );
        assert_eq!(g.city_at(r.site).is_some(), watch);
        assert_eq!(g.city_at(r.hill).is_some(), !watch);
        assert!(!g.is_at_war(0, 1));
    }
}

#[cfg(any())]
fn a_reported_border_is_needed_and_the_hill_must_still_be_free() {
    let mut r = race();
    r.g.unseen_major_borders.clear();
    assert_eq!(r.step(), None);
    r.g.unseen_major_borders.insert(r.border);
    r.g.players[0].explored.remove(&r.border);
    assert_eq!(r.step(), None);
    r.g.players[0].explored.insert(r.border);
    r.g.spawn_test_unit("warrior", 0, r.hill);
    assert_eq!(r.step(), None);
}

#[cfg(any())]
fn an_unseen_or_impassable_approach_and_a_refused_site_leave_the_scout_free() {
    let mut r = race();
    let between = (r.hill.0 + 1, r.hill.1 - 1);
    r.g.players[0].explored.remove(&between);
    assert_eq!(r.step(), None);
    r.g.players[0].explored.insert(between);
    std::sync::Arc::make_mut(&mut r.g.blocked_city_sites).insert(r.site);
    assert_eq!(r.step(), None);
    std::sync::Arc::make_mut(&mut r.g.blocked_city_sites).clear();
    mountain(&mut r.g, between);
    assert_eq!(r.step(), None);
}

#[cfg(any())]
fn an_escort_wound_or_abandoned_route_leaves_the_scout_alone() {
    let mut r = race();
    r.ai.settler_guards.insert(r.settler, r.scout);
    assert_eq!(r.step(), None);
    r.ai.settler_guards.clear();
    r.g.units.get_mut(&r.scout).unwrap().hp = 60;
    assert_eq!(r.step(), None);
    r.g.units.get_mut(&r.scout).unwrap().hp = 100;
    r.ai.settler_targets.clear();
    assert_eq!(r.step(), None);
    r.ai.settler_targets.insert(r.settler, r.site);
    r.g.remove_unit(r.settler);
    assert_eq!(r.step(), None);
}

#[cfg(any())]
fn a_flat_field_or_a_claimed_post_never_delays_exploration() {
    let mut r = race();
    r.g.map.tiles.get_mut(&r.hill).unwrap().hills = false;
    assert_eq!(r.step(), None);
    r.g.map.tiles.get_mut(&r.hill).unwrap().hills = true;
    r.ai.recon_disruption.blocks.insert(999, r.hill);
    assert_eq!(r.step(), None);
    r.ai.recon_disruption.blocks.clear();
    r.ai.recon_disruption.pickets.insert(999, r.hill);
    assert_eq!(r.step(), None);
    r.ai.recon_disruption.pickets.clear();
    r.ai.recon_disruption.turn = None;
    assert_eq!(r.step(), None);
}

#[cfg(any())]
fn a_guard_on_the_site_or_a_new_war_frees_the_scout() {
    let mut r = race();
    let guard = r.g.spawn_test_unit("warrior", 0, r.site);
    assert_eq!(r.step(), None);
    r.g.remove_unit(guard);
    r.g.apply(0, &crate::game::Action::DeclareWar { player: 1 })
        .unwrap();
    assert_eq!(r.step(), None);
}
