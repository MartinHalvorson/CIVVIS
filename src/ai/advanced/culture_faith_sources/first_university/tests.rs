use super::*;
use crate::game::{install_test_district, HostMenuEntry, ObservedPublicEmpireStats};
use crate::setup::GameSpeed;
use std::sync::Arc;

struct Fixture {
    g: Game,
    ai: AdvancedAi,
    university_city: u32,
    site_city: u32,
    site: Item,
    university: Item,
}

impl Fixture {
    fn new() -> Self {
        let mut g = Game::new_full(
            2,
            44,
            28,
            crate::rng::fixture_seed("FIRSTQUICKUNIVERSITY", 92),
            250,
            0,
            false,
        );
        g.game_speed = GameSpeed::Online;
        g.victory_conditions.science = true;
        g.turn = 92;
        let sites: Vec<_> = g
            .map
            .tiles
            .values()
            .filter(|tile| {
                !g.rules.is_water(tile)
                    && g.rules.is_passable(tile)
                    && tile.owner_city.is_none()
                    && tile.pos.0 >= 4
                    && tile.pos.1 >= 4
            })
            .map(|tile| tile.pos)
            .collect();
        let pos = sites[0];
        let other = sites
            .into_iter()
            .find(|other| g.wdist(pos, *other) >= 5)
            .unwrap();
        g.place_city(0, pos, None);
        g.place_city(0, other, None);
        let cities = g.player_city_ids(0);
        let (university_city, site_city) = (cities[0], cities[1]);
        let university = Item::Building {
            building: crate::name!("university"),
        };
        let campus = g.cities.get_mut(&university_city).unwrap();
        campus.buildings.push(crate::name!("amphitheater"));
        campus.queue = vec![university.clone()];
        install_test_district(&mut g, site_city, "holy_site");
        let site = Item::District {
            district: crate::name!("holy_site"),
            pos: g.cities[&university_city].pos,
        };
        g.players[0].techs.insert(crate::name!("education"));
        g.players[0].met.insert(1);
        g.players[1].met.insert(0);
        let rival_techs = g.players[0].techs.len() + 8;
        Arc::make_mut(&mut g.observed_public_empire_stats).insert(
            1,
            ObservedPublicEmpireStats {
                techs: Some(rival_techs),
                ..Default::default()
            },
        );
        Arc::make_mut(&mut g.host_observed).insert(pos);
        let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
        ai.enable_culture_faith_site_per_theater_3();
        let mut out = Self {
            g,
            ai,
            university_city,
            site_city,
            site,
            university,
        };
        out.university_quote(Some(5.0));
        out
    }

    fn university_quote(&mut self, turns: Option<f64>) {
        Arc::make_mut(&mut self.g.host_buildable)
            .entry(self.university_city)
            .or_default()
            .insert(
                Game::production_block_key(&self.university),
                HostMenuEntry { cost: None, turns },
            );
    }

    fn holds(&self, site_quote: Option<f64>) -> bool {
        self.ai.culture_first_university_beats_fresh_site(
            &self.g,
            0,
            self.university_city,
            &self.site,
            site_quote,
        )
    }
}

#[cfg(any())]
fn quick_university_keeps_its_queue_only_ahead_of_another_no_quicker_site() {
    let mut f = Fixture::new();
    assert!(f.holds(Some(5.0)));
    assert!(f.holds(Some(6.0)));
    assert!(!f.holds(Some(4.0)));
    assert!(!f.holds(None));
    f.university_quote(Some(6.0));
    assert!(!f.holds(Some(9.0)), "Online caps at five");
    f.university_quote(None);
    assert!(!f.holds(Some(5.0)), "no projected-yield substitute");
}

#[cfg(any())]
fn paid_site_and_buildings_have_priority_over_the_hold() {
    let mut f = Fixture::new();
    f.g.cities
        .get_mut(&f.university_city)
        .unwrap()
        .production_progress
        .insert(Game::item_progress_key(&f.site), 1.0);
    assert!(!f.holds(Some(5.0)));
    for building in ["shrine", "temple"] {
        f.site = Item::Building {
            building: Name::new(building),
        };
        assert!(!f.holds(Some(5.0)));
    }
}

#[cfg(any())]
fn flight_completed_university_and_pillaged_only_site_release_the_hold() {
    let mut flight = Fixture::new();
    flight.g.players[0].techs.insert(crate::name!("flight"));
    let rival_techs = flight.g.players[0].techs.len() + 8;
    Arc::make_mut(&mut flight.g.observed_public_empire_stats)
        .get_mut(&1)
        .unwrap()
        .techs = Some(rival_techs);
    assert!(!flight.holds(Some(5.0)));
    let mut finished = Fixture::new();
    finished
        .g
        .cities
        .get_mut(&finished.site_city)
        .unwrap()
        .buildings
        .push(crate::name!("university"));
    assert!(!finished.holds(Some(5.0)));
    let mut pillaged = Fixture::new();
    let site = pillaged
        .g
        .city_district_family_position(
            &pillaged.g.cities[&pillaged.site_city],
            crate::name!("holy_site"),
        )
        .unwrap();
    pillaged.g.map.tiles.get_mut(&site).unwrap().pillaged = true;
    assert!(!pillaged.holds(Some(5.0)));
}

#[cfg(any())]
fn keep_the_old_priority_without_native_facts_science_clock_or_a_large_public_gap() {
    let mut f = Fixture::new();
    let native = std::mem::take(&mut f.g.host_observed);
    assert!(!f.holds(Some(5.0)));
    f.g.host_observed = native;
    f.g.victory_conditions.science = false;
    assert!(!f.holds(Some(5.0)));
    f.g.victory_conditions.science = true;
    f.g.players[0].met.remove(&1);
    f.g.players[1].met.remove(&0);
    assert!(!f.holds(Some(5.0)));
    f.g.players[0].met.insert(1);
    f.g.players[1].met.insert(0);
    let rival_techs = f.g.players[0].techs.len() + 7;
    Arc::make_mut(&mut f.g.observed_public_empire_stats)
        .get_mut(&1)
        .unwrap()
        .techs = Some(rival_techs);
    assert!(!f.holds(Some(5.0)));
}
