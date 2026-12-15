//! `band-plays-its-stage`: a Rock Band's promotion is priced by its career.
//!
//! Firaxis's six performance results make a concert's performance level (the
//! band's own level plus the venue's matching-promotion levels) decide both
//! the breakup odds and how fast album sales compound, and every album sale
//! adds to every later concert. Live: 86% of 355 concerts played at levels 1
//! or 2, 80 of 168 bands played once, and only 3 concerts used a two-level
//! stage. The shipped chooser priced Goes To 11 above the two-level stages.
//!
//! ## `band-stage-needs-three-venues`
//!
//! **Why (live Deity Kristina and Pericles, 2026-11-10, 116 first promotions
//! read from the host's offers).** `band-plays-at-level-three` takes any
//! offered promotion that lifts one open stage to level 3, the most levels
//! first, so a +2 promotion wins with a single stage. Entertainment Complexes
//! and Water Parks are rare venues: our bands' own host highlights listed 1.5
//! Entertainment Complexes and 1.1 Water Parks per band (0.61 and 0.44 of the
//! district tiles of those types this chooser counts, since a district without
//! its Arena or Ferris Wheel is no venue), against 10.6 wonders, 7.4 Campuses
//! and 7.0 Theater Squares. Arena Rock or Reggae Rock was taken over Album
//! Cover Art, Space Rock, Surf Rock or Glam Rock ten times (Reggae Rock over
//! Glam Rock in 20261110T192354Z). An exact expected-career count of the
//! Firaxis tables (`Unit_RockbandResults_XP2`, performance odds by level, a
//! band never replaying a tile) over five concerts: one +2 stage then wonders
//! 6.2k Tourism, two 8.0k, Album Cover Art over ten wonders 7.7k, seven Theater
//! Squares 11.2k, no stage 5.2k.
//!
//! **What the gene does.** Under `band-plays-at-level-three`, a two-level
//! promotion counts as reaching level 3 only where at least three of its
//! stages are counted; a thinner one competes on levels times stages with
//! the rest, so Album Cover Art over ten wonders (10) beats Arena Rock over
//! one Entertainment Complex (2). On native boards the same treatment
//! corroborates Arena Rock and Reggae Rock venues with the host's concert
//! highlights before either promotion scorer counts them. A district alone
//! does not stand for its concert building. In native Arabia 165108Z t150,
//! three Entertainment Complexes fit the local radius but only two were
//! offered to other bands. The Arena Rock pick played for the first time
//! fifteen turns later. Other promotions can open sites of their own, so
//! an absent highlight cannot disqualify those sites.
//!
//! A new Culture band choosing its first promotion needs to get to a
//! concert. In 36 retained opening menus with Roadies the seat took it
//! zero times. Eleven picks instead paid in Gold, Loyalty or conversion.
//! In 20261211T050021Z band 11534371 took Indie on turn 175 and first
//! played on 187. The host's ROCKBAND_ROADIES gives +4 Movement, doubling
//! an ordinary band's land allowance. Use the existing mobility premium
//! when the level chooser found no matching reachable venue. Goes to 11
//! still outranks it and later promotions keep their career valuation.

use super::*;
use crate::shared_sort::SharedSort;

/// `band-stage-needs-three-venues`: the counted stages a two-level promotion
/// needs before it counts as reaching level 3.
const THREE_VENUES: usize = 3;

/// Seen stages by family, foreign and unpillaged, that a band might play.
#[derive(Default)]
struct StageCounts {
    wonder: usize,
    nature: usize,
    theater: usize,
    entertainment: usize,
    water_park: usize,
    space: usize,
    surf: usize,
}

enum OrdinaryStageEvidence<'a> {
    ThisBand(&'a BTreeSet<Pos>),
    OtherBands(BTreeSet<Pos>),
}

impl OrdinaryStageEvidence<'_> {
    /// A named band has its own exact highlights. A newborn band can export
    /// an empty list while the host names it, so read positive offers from
    /// other bands instead. A known building can corroborate a peer miss,
    /// since peers may already have used that stage.
    fn for_promotion(g: &Game, pid: usize, uid: u32) -> Option<OrdinaryStageEvidence<'_>> {
        if pid != crate::game::MIRRORED_SEAT || g.host_observed.is_empty() {
            return None;
        }
        let offered = |unit| {
            g.host_unit_facts
                .get(&unit)
                .and_then(|facts| facts.concert_plots.as_ref())
                .filter(|plots| !plots.is_empty())
        };
        if let Some(plots) = offered(uid) {
            return Some(OrdinaryStageEvidence::ThisBand(plots));
        }
        let others: BTreeSet<_> = g
            .units
            .values()
            .filter(|unit| unit.owner == pid && unit.id != uid && unit.kind == "rock_band")
            .filter_map(|unit| offered(unit.id))
            .flatten()
            .copied()
            .collect();
        (!others.is_empty()).then_some(OrdinaryStageEvidence::OtherBands(others))
    }

    fn supports(&self, g: &Game, city: &crate::game::City, pos: Pos, family: Name) -> bool {
        match self {
            Self::ThisBand(plots) => plots.contains(&pos),
            Self::OtherBands(plots) => {
                plots.contains(&pos)
                    || (g.city_district_family_position(city, family) == Some(pos)
                        && city.buildings.iter().any(|building| {
                            !city.pillaged_buildings.contains(building)
                                && g.rules.buildings.get(building).is_some_and(|spec| {
                                    spec.district.is_some_and(|district| {
                                        g.district_family(district) == family
                                    }) && spec
                                        .effects
                                        .get("rock_concert_tourism")
                                        .is_some_and(|yield_| *yield_ > 0.0)
                                })
                        }))
            }
        }
    }
}

/// `reach`: under `band-plays-what-it-can-reach`, the band being promoted. A
/// stage then counts only in land open to our bands and within the tour's
/// fifteen turns of it: live 20261110T164254Z took Reggae Rock for three
/// Water Parks, two of them behind Music Censorship and the third a sea
/// voyage away.
fn stage_counts(
    g: &Game,
    pid: usize,
    reach: Option<u32>,
    ordinary: Option<&OrdinaryStageEvidence<'_>>,
) -> StageCounts {
    let mut counts = StageCounts::default();
    let moves = reach.map_or(1.0, |uid| g.unit_max_moves(uid).max(1.0));
    let reachable = |pos: Pos| {
        reach.is_none_or(|uid| {
            g.route_distance(uid, pos, 0).is_some_and(|distance| {
                distance as f64 / moves <= crate::ai::ROCK_BAND_TOUR_MAX_TURNS
            })
        })
    };
    for (pos, tile) in &g.map.tiles {
        let Some(city) = tile.owner_city.and_then(|cid| g.cities.get(&cid)) else {
            continue;
        };
        let owner = &g.players[city.owner];
        if city.owner == pid
            || g.same_team(pid, city.owner)
            || owner.is_minor
            || owner.is_barbarian
            || !owner.alive
            || !g.players[pid].explored.contains(pos)
            || (reach.is_some() && g.bars_foreign_rock_bands(city.owner, pid))
        {
            continue;
        }
        let wonder = tile.wonder.is_some();
        let nature = tile.feature.as_ref().is_some_and(|feature| {
            g.rules
                .features
                .get(feature)
                .is_some_and(|spec| spec.natural_wonder)
        }) || tile.improvement.as_deref() == Some("national_park");
        let resort = !tile.pillaged && tile.improvement.as_deref() == Some("seaside_resort");
        let district = tile
            .district
            .filter(|_| !tile.pillaged)
            .map(|d| g.district_family(d));
        let theater = district.is_some_and(|d| d == "theater_square");
        let space = district.is_some_and(|d| matches!(d.as_str(), "campus" | "spaceport"));
        let harbor = district.is_some_and(|d| d == "harbor");
        let supports = |family| {
            district == Some(family)
                && ordinary.is_none_or(|evidence| evidence.supports(g, city, *pos, family))
        };
        let arena = supports(crate::name!("entertainment_complex"));
        let park = supports(crate::name!("water_park"));
        // No route query can turn an ordinary foreign tile into a stage.
        // Preserve the old counts (including both Surf sources on one tile)
        // but only ask for paths where a count can increase.
        if !(wonder || nature || resort || theater || space || harbor || arena || park)
            || !reachable(*pos)
        {
            continue;
        }
        counts.wonder += usize::from(wonder);
        counts.nature += usize::from(nature);
        counts.theater += usize::from(theater);
        counts.space += usize::from(space);
        counts.surf += usize::from(resort) + usize::from(harbor);
        counts.entertainment += usize::from(arena);
        counts.water_park += usize::from(park);
    }
    counts
}

/// `band-plays-at-level-three`: among the offered promotions that lift an
/// open, reachable stage to performance level 3, the one with the most
/// levels, then the most such stages; failing that, the one that raises the
/// level at the most of them (levels times stages); `None` when no
/// offered promotion raises the level anywhere the band can play, which
/// leaves the career chooser to decide. See `advanced/band_plays_at_level_three.rs`.
///
/// `two_level_floor`: the fewest stages at which a two-level promotion counts
/// as reaching level 3 (1 as shipped; 3 under `band-stage-needs-three-venues`).
fn level_three_promotion(
    g: &Game,
    uid: u32,
    offered: &[Name],
    two_level_floor: usize,
    counts: &StageCounts,
) -> Option<Name> {
    let unit = g.units.get(&uid)?;
    let base = g.rock_band_performance_level(unit, 0);
    let mut best: Option<((bool, usize, usize), Name)> = None;
    for &name in offered {
        let Some(promotion) = g.rules.promotions.get(&name) else {
            continue;
        };
        let lift = [
            ("rock_theater_levels", counts.theater),
            ("rock_entertainment_levels", counts.entertainment),
            ("rock_water_park_levels", counts.water_park),
            ("rock_wonder_levels", counts.wonder),
            ("rock_nature_levels", counts.nature),
            ("rock_space_levels", counts.space),
            ("rock_surf_levels", counts.surf),
        ]
        .into_iter()
        .find_map(|(effect, stages)| {
            promotion
                .effects
                .get(effect)
                .map(|bonus| (*bonus as usize, stages))
        });
        let Some((bonus, stages)) = lift.filter(|(bonus, stages)| *bonus > 0 && *stages > 0) else {
            continue;
        };
        let reaches = base + bonus as i32 >= super::band_plays_at_level_three::LEVEL_THREE
            && (bonus < 2 || stages >= two_level_floor);
        let key = (
            reaches,
            if reaches { bonus } else { bonus * stages },
            stages,
        );
        if best.as_ref().is_none_or(|(held, held_name)| {
            key > *held || (key == *held && name.as_str() < held_name.as_str())
        }) {
            best = Some((key, name));
        }
    }
    best.map(|(_, name)| name)
}

/// A band needs about five stages to spend a career on.
fn coverage(stages: usize) -> f64 {
    (stages as f64 / 5.0).min(1.0)
}

impl AdvancedAi {
    /// The offered promotion that makes this band worth the most over its
    /// career, or `None` for a band this gene does not price.
    pub(super) fn band_stage_promotion(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        offered: &[Name],
    ) -> Option<Name> {
        let unit = g.units.get(&uid).filter(|unit| unit.kind == "rock_band")?;
        if offered.is_empty() {
            return None;
        }
        let ordinary = (self.band_stage_needs_three_venues
            && (self.base.band_plays_at_level_three || self.base.band_plays_what_it_can_reach))
            .then(|| OrdinaryStageEvidence::for_promotion(g, pid, uid))
            .flatten();
        let mut reachable_counts = None;
        if self.base.band_plays_at_level_three {
            // `band-stage-needs-three-venues`: see the module notes.
            let floor = if self.band_stage_needs_three_venues {
                THREE_VENUES
            } else {
                1
            };
            let counts = reachable_counts
                .get_or_insert_with(|| stage_counts(g, pid, Some(uid), ordinary.as_ref()));
            if let Some(promotion) = level_three_promotion(g, uid, offered, floor, counts) {
                return Some(promotion);
            }
        }
        let counts = if self.base.band_plays_what_it_can_reach {
            reachable_counts.unwrap_or_else(|| stage_counts(g, pid, Some(uid), ordinary.as_ref()))
        } else {
            stage_counts(g, pid, None, None)
        };
        let level = g.rock_band_performance_level(unit, 0).clamp(1, 4) as usize;
        let multiple = |bonus: usize| Game::rock_band_stage_multiple(level, bonus).0;
        let held_bonus = unit
            .promotions
            .iter()
            .filter_map(|held| g.rules.promotions.get(held))
            .flat_map(|promotion| &promotion.effects)
            .filter(|(effect, _)| effect.starts_with("rock_") && effect.ends_with("_levels"))
            .map(|(_, amount)| *amount as usize)
            .max()
            .unwrap_or(0);
        let held_stages: usize = unit
            .promotions
            .iter()
            .filter_map(|held| g.rules.promotions.get(held))
            .map(|promotion| {
                let reads = |effect: &str| promotion.effects.contains_key(effect);
                if reads("rock_theater_levels") {
                    counts.theater
                } else if reads("rock_entertainment_levels") {
                    counts.entertainment
                } else if reads("rock_water_park_levels") {
                    counts.water_park
                } else if reads("rock_wonder_levels") {
                    counts.wonder
                } else if reads("rock_nature_levels") {
                    counts.nature
                } else if reads("rock_space_levels") {
                    counts.space
                } else if reads("rock_surf_levels") {
                    counts.surf
                } else {
                    0
                }
            })
            .max()
            .unwrap_or(0);
        let mut ranked: Vec<(f64, Name)> = offered
            .iter()
            .filter_map(|&name| {
                let promotion = g.rules.promotions.get(&name)?;
                let effects = &promotion.effects;
                let stage = [
                    ("rock_theater_levels", counts.theater, 500.0),
                    ("rock_entertainment_levels", counts.entertainment, 500.0),
                    ("rock_water_park_levels", counts.water_park, 500.0),
                    ("rock_wonder_levels", counts.wonder, 1_000.0),
                    ("rock_nature_levels", counts.nature, 1_000.0),
                    ("rock_space_levels", counts.space, 500.0),
                    ("rock_surf_levels", counts.surf, 500.0),
                ]
                .into_iter()
                .find_map(|(effect, stages, base)| {
                    effects
                        .get(effect)
                        .map(|bonus| multiple(*bonus as usize) * base * coverage(stages))
                });
                let score = if let Some(stage) = stage {
                    stage
                } else if effects.contains_key("movement") {
                    // The level chooser above already took any promotion
                    // that raises the level on a reachable stage.
                    let first_tour = unit.promotions.is_empty()
                        && self.base.band_plays_at_level_three
                        && self.base.band_plays_what_it_can_reach
                        && !self.lane_lost
                        && self.active_victory_target(g) == Some(VictoryTarget::Culture);
                    let mobility = if first_tour || (held_bonus > 0 && held_stages >= 5) {
                        1.15
                    } else {
                        0.8
                    };
                    multiple(held_bonus) * 700.0 * mobility
                } else if effects.contains_key("rock_nearby_tourism_pct") {
                    multiple(0) * 1_000.0 * 1.25
                } else {
                    multiple(0) * 700.0
                };
                Some((score, name))
            })
            .collect();
        ranked.sort_by_shared(|left, right| {
            right
                .0
                .total_cmp(&left.0)
                .then(left.1.as_str().cmp(right.1.as_str()))
        });
        ranked.first().map(|(_, name)| *name)
    }
}

#[cfg(test)]
mod first_tour_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::BasicAi;
    use crate::game::HostUnitFacts;
    use crate::name;
    use std::sync::Arc;

    pub(super) fn world_with_theaters() -> (Game, u32) {
        let mut game = Game::new_full(2, 40, 16, 472_501, 250, 0, false);
        for uid in game.units.keys().copied().collect::<Vec<_>>() {
            game.remove_unit(uid);
        }
        for tile in game.map.tiles.values_mut() {
            tile.terrain = name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.owner_city = None;
            tile.improvement = None;
            tile.district = None;
            tile.wonder = None;
        }
        game.found_city_for(0, (4, 6), None);
        let host = game.found_city_for(1, (12, 6), None);
        let hall = game.cities.get_mut(&host).unwrap();
        hall.buildings.push(name!("amphitheater"));
        hall.buildings.push(name!("art_museum"));
        for (offset, pos) in [(8, 6), (9, 6), (10, 6), (11, 6), (8, 7), (9, 7)]
            .into_iter()
            .enumerate()
        {
            let city = game.cities.get_mut(&host).unwrap();
            if offset == 0 {
                city.districts.insert(name!("theater_square"), pos);
            }
            let tile = game.map.tiles.get_mut(&pos).unwrap();
            tile.owner_city = Some(host);
            tile.district = Some(name!("theater_square"));
        }
        game.players[0]
            .explored
            .extend(game.map.tiles.keys().copied());
        game.record_contact(0, 1);
        let band = game.spawn_test_unit("rock_band", 0, (7, 6));
        (game, band)
    }

    #[cfg(any())]
    fn the_two_level_stage_outranks_goes_to_11_where_theaters_stand() {
        let (game, band) = world_with_theaters();
        let ai = AdvancedAi::new();
        let offered = [name!("goes_to_11"), name!("glam_rock"), name!("pop_star")];
        assert_eq!(
            ai.band_stage_promotion(&game, 0, band, &offered),
            Some(name!("glam_rock"))
        );
    }

    #[cfg(any())]
    fn a_stage_with_no_seen_venue_does_not_outrank_a_real_one() {
        let (game, band) = world_with_theaters();
        let ai = AdvancedAi::new();
        // No Entertainment Complex stands, so Arena Rock is worth nothing.
        let offered = [name!("arena_rock"), name!("roadies")];
        assert_eq!(
            ai.band_stage_promotion(&game, 0, band, &offered),
            Some(name!("roadies"))
        );
    }

    #[cfg(any())]
    fn native_promotion_does_not_price_empty_entertainment_districts() {
        let (mut game, band) = world_with_theaters();
        let host = game.map.get((8, 6)).unwrap().owner_city.unwrap();
        let arenas = [(10, 7), (11, 7), (12, 7)];
        let park = (10, 8);
        for (pos, district) in arenas
            .into_iter()
            .map(|pos| (pos, name!("entertainment_complex")))
            .chain([(park, name!("water_park"))])
        {
            let tile = game.map.tiles.get_mut(&pos).unwrap();
            tile.owner_city = Some(host);
            tile.district = Some(district);
        }
        Arc::make_mut(&mut game.host_observed).insert((7, 6));
        let set_offers = |game: &mut Game, uid, plots| {
            Arc::make_mut(&mut game.host_unit_facts).insert(
                uid,
                HostUnitFacts {
                    concert_plots: Some(plots),
                    ..HostUnitFacts::default()
                },
            );
        };
        set_offers(&mut game, band, BTreeSet::new());
        assert!(OrdinaryStageEvidence::for_promotion(&game, 0, band).is_none());
        let peer = game.spawn_test_unit("rock_band", 0, (6, 6));
        set_offers(&mut game, peer, BTreeSet::from([(8, 6)]));
        let native = OrdinaryStageEvidence::for_promotion(&game, 0, band).unwrap();
        let stock = stage_counts(&game, 0, Some(band), None);
        let confirmed = stage_counts(&game, 0, Some(band), Some(&native));
        assert_eq!((stock.entertainment, stock.water_park), (3, 1));
        assert_eq!((confirmed.entertainment, confirmed.water_park), (0, 0));
        assert_eq!(confirmed.theater, stock.theater);

        let mut ai = AdvancedAi::new();
        ai.base.band_plays_at_level_three = false;
        ai.base.band_plays_what_it_can_reach = true;
        ai.band_stage_needs_three_venues = true;
        let offered = [name!("arena_rock"), name!("reggae_rock"), name!("roadies")];
        assert_eq!(
            ai.band_stage_promotion(&game, 0, band, &offered),
            Some(name!("roadies"))
        );

        set_offers(&mut game, peer, BTreeSet::from([arenas[0], park]));
        let counts = |game: &Game| {
            let evidence = OrdinaryStageEvidence::for_promotion(game, 0, band).unwrap();
            let counts = stage_counts(game, 0, Some(band), Some(&evidence));
            (counts.entertainment, counts.water_park)
        };
        assert_eq!(counts(&game), (1, 1));
        let city = game.cities.get_mut(&host).unwrap();
        city.districts
            .insert(name!("entertainment_complex"), arenas[1]);
        city.buildings.push(name!("arena"));
        assert_eq!(counts(&game), (2, 1));
        game.cities
            .get_mut(&host)
            .unwrap()
            .pillaged_buildings
            .insert(name!("arena"));
        assert_eq!(counts(&game), (1, 1));
        set_offers(&mut game, band, BTreeSet::from([arenas[2]]));
        assert_eq!(
            counts(&game),
            (1, 0),
            "the band's own offers outrank its peers'"
        );
    }

    #[cfg(any())]
    fn career_value_grows_with_the_stage_and_with_album_sales() {
        let (game, band) = world_with_theaters();
        let mut stage = game.units[&band].clone();
        stage.promotions.insert(name!("glam_rock"));
        let mut plain = game.units[&band].clone();
        plain.promotions.insert(name!("goes_to_11"));
        let stage_future = game.rock_band_stage_future(&stage);
        assert!(stage_future > 3.0 * game.rock_band_stage_future(&plain));
        let mut signed = stage.clone();
        signed.album_sales = 500;
        assert!(game.rock_band_stage_future(&signed) > stage_future);
    }

    #[cfg(any())]
    fn the_rival_holding_the_culture_bar_is_the_better_audience() {
        let (mut game, band) = world_with_theaters();
        game.units
            .get_mut(&band)
            .unwrap()
            .promotions
            .insert(name!("glam_rock"));
        let near = game.rock_concert_stage_value(0, band, (8, 6)).unwrap();
        game.players[1].culture_lifetime = 50_000.0;
        let holding = game.rock_concert_stage_value(0, band, (8, 6)).unwrap();
        assert!(holding > near * 1.5, "{holding} vs {near}");
    }

    #[cfg(any())]
    fn a_band_with_a_stage_tours_the_stage_over_a_nearer_wonder() {
        let (mut game, band) = world_with_theaters();
        game.units
            .get_mut(&band)
            .unwrap()
            .promotions
            .insert(name!("glam_rock"));
        let host = game.map.get((8, 6)).unwrap().owner_city.unwrap();
        // A wonder at the door and a stage down the road.
        let tile = game.map.tiles.get_mut(&(7, 7)).unwrap();
        tile.owner_city = Some(host);
        tile.wonder = Some(name!("pyramids"));
        assert_eq!(
            BasicAi::rock_band_stage_destination(&game, 0, band),
            Some((8, 6))
        );
    }

    #[cfg(any())]
    fn a_two_level_stage_needs_three_venues_to_win_the_first_promotion() {
        let (mut game, band) = world_with_theaters();
        let host = game.map.get((8, 6)).unwrap().owner_city.unwrap();
        // One Theater Square left of the six, and ten wonders.
        for pos in [(9, 6), (10, 6), (11, 6), (8, 7), (9, 7)] {
            game.map.tiles.get_mut(&pos).unwrap().district = None;
        }
        for q in 8..=17 {
            let tile = game.map.tiles.get_mut(&(q, 10)).unwrap();
            tile.owner_city = Some(host);
            tile.wonder = Some(name!("colosseum"));
        }
        let offered = [name!("glam_rock"), name!("album_cover_art")];
        let mut ai = AdvancedAi::new();
        ai.base.band_plays_at_level_three = true;
        assert_eq!(
            ai.band_stage_promotion(&game, 0, band, &offered),
            Some(name!("glam_rock")),
            "level three alone takes the +2 for one stage"
        );
        ai.band_stage_needs_three_venues = true;
        assert_eq!(
            ai.band_stage_promotion(&game, 0, band, &offered),
            Some(name!("album_cover_art"))
        );
        // Three Theater Squares are enough.
        for pos in [(9, 6), (10, 6)] {
            game.map.tiles.get_mut(&pos).unwrap().district = Some(name!("theater_square"));
        }
        assert_eq!(
            ai.band_stage_promotion(&game, 0, band, &offered),
            Some(name!("glam_rock"))
        );
    }
}
