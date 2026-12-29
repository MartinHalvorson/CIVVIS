//! Great People: writing the host's Great People state into the rebuilt game.
//!
//! `apply_great_person_points`, and the live offer blockers and activation
//! needs the host reports (`apply_live_great_person_offer_blockers`,
//! `apply_live_great_person_activation_needs`).
//!
//! Moved verbatim out of `mirror.rs` (2026-11-05). `mirror.rs` re-exports
//! everything here, so every path is unchanged. Items the rest of `mirror`
//! uses are `pub(super)`; the code is otherwise unchanged.

use super::*;

/// Replace CIVVIS's inferred Governor state with the authoritative Firaxis roster.
///
/// Rebuilding cities and completed Civics alone is insufficient: title sources are
/// not all Civics, and neither appointments, promotions nor assignments are derived
/// facts. Without this pass CIVVIS spends the same titles on every reconstructed
/// turn and repeatedly appoints Governors already visible in the host game.
/// Carry the Great Person race across from the host.
///
/// Deliberately **not** part of `apply_governor_state`: that function returns
/// early when the host reports no governors, and the Great Person race has
/// nothing to do with governors. Bundling them would have made this arrive only
/// in games that already had a Governor appointed, which is precisely the kind
/// of silent conditional the mirror has been bitten by before.
pub(super) fn apply_great_person_points(
    game: &mut crate::game::Game,
    state: &StateSnapshot,
    unmapped: &mut Vec<String>,
) {
    apply_live_great_person_activation_needs(game, state, unmapped);
    // Civilization VI names the class `GREAT_PERSON_CLASS_SCIENTIST`; CIVVIS
    // keys the same thing `scientist`. The nine classes correspond one to one,
    // so the translation is the suffix, lowercased — and an unrecognised class
    // is reported rather than dropped, because a new expansion adding one is
    // exactly the case where silence would be wrong.
    if let Some(points) = state.great_person_points.as_ref() {
        let mut gpp = BTreeMap::new();
        for (class, total) in points {
            match class.strip_prefix("GREAT_PERSON_CLASS_") {
                Some(kind) if !kind.is_empty() => {
                    gpp.insert(kind.to_ascii_lowercase(), *total);
                }
                _ => {
                    let issue = format!("great_person_class:{class}");
                    if !unmapped.contains(&issue) {
                        unmapped.push(issue);
                    }
                }
            }
        }
        game.players[0].gpp = gpp;
    }
    game.players[0].live_great_person_rival_points =
        state.great_person_rival_points.as_ref().map(|rivals| {
            rivals
                .iter()
                .filter_map(|(class, banks)| {
                    let kind = class.strip_prefix("GREAT_PERSON_CLASS_")?;
                    Some((kind.to_ascii_lowercase(), banks.clone()))
                })
                .collect()
        });
    // The live game says who is on offer and what they cost, and both go on
    // the board, so the AI values and prices the person it would recruit. An
    // older export without the names leaves the engine's own person at the live
    // price: cost minus banked points is what gates the order.
    if let Some(costs) = state.great_person_costs.as_ref() {
        for (class, cost) in costs {
            let Some(kind) = class.strip_prefix("GREAT_PERSON_CLASS_") else {
                let issue = format!("great_person_cost_class:{class}");
                if !unmapped.contains(&issue) {
                    unmapped.push(issue);
                }
                continue;
            };
            let kind = kind.to_ascii_lowercase();
            let person = state
                .great_person_offers
                .as_ref()
                .and_then(|offers| offers.get(class))
                .and_then(live_individual);
            game.name_great_person_offer(&kind, person.as_deref(), *cost);
        }
    }
    // Which classes have nobody left to recruit anywhere on the host's
    // timeline — the last Great Scientist claimed by anyone — because
    // Firaxis pays such a class's points out as Faith from then on. The mod
    // says so outright (`great_person_exhausted`); before that field, the
    // cost map named every class with an unclaimed entry, so a class with
    // points and no cost was the same answer — except on the turn every
    // class is gone, when the map is `nil` and says nothing. Carry the host's
    // roster rather than CIVVIS's, whose named list is not the host's; `None`
    // on an older export keeps the engine's own answer.
    let kind_of = |class: &str| {
        class
            .strip_prefix("GREAT_PERSON_CLASS_")
            .filter(|kind| !kind.is_empty())
            .map(str::to_ascii_lowercase)
    };
    game.players[0].live_great_person_exhausted = match (
        state.great_person_exhausted.as_ref(),
        state.great_person_costs.as_ref(),
    ) {
        (Some(exhausted), _) => Some(
            exhausted
                .iter()
                .filter_map(|class| kind_of(class))
                .collect(),
        ),
        (None, Some(costs)) => Some(
            state
                .great_person_points
                .iter()
                .flat_map(|points| points.keys())
                .filter(|class| !costs.contains_key(*class))
                .filter_map(|class| kind_of(class))
                .collect(),
        ),
        (None, None) => None,
    };
    game.players[0].live_open_great_work_slots = live_open_great_work_slots(&game.rules, state);
    apply_live_great_person_offer_blockers(game, state, unmapped);
}

/// Carry physical Great People with no currently legal use back into planning.
///
/// The unit-order bridge can already activate a person in place or walk them to
/// any host-provided activation plot. An empty plot list is the remaining hard
/// case: movement cannot solve it, and without this signal the production AI
/// never learns that a district, Great Work slot, Wonder, or eligible military
/// unit is now a prerequisite for consuming an asset the empire already owns.
fn apply_live_great_person_activation_needs(
    game: &mut crate::game::Game,
    state: &StateSnapshot,
    unmapped: &mut Vec<String>,
) {
    let mut needs = Vec::new();
    for unit in &state.units {
        let Some(person) = unit.great_person.as_ref() else {
            continue;
        };
        if person.can_activate {
            continue;
        }
        // A non-empty plot list is only proof of a *place*, not of a use:
        // `GetActivationHighlightPlots` highlights a cultural person's
        // district whether or not a compatible Great Work slot is free.
        // Seven Writers, Artists and Musicians stood on one Theater plot for
        // thirty-plus turns on run civvis-20260817T010950Z, unactivatable,
        // while this gate read their nine highlighted plots as "nothing to
        // build".
        //
        // The tiebreaker was the host's empire-wide empty-slot count, and it
        // was the wrong question — see `StateGreatPerson::slot_starved`. Nine
        // cultural people idled the WHOLE of run civvis-20260822T020434Z with
        // that count reading 24, 4 and 2 while every plot the host offered
        // them read `slot_open: false`. Ask instead whether this person can
        // reach a slot; zero empire-wide is still a need, and still counted.
        let slot_starved = person.slot_starved();
        if !person.activation_plots.is_empty() && !slot_starved {
            continue;
        }
        let kind = person
            .class
            .as_deref()
            .and_then(|class| class.strip_prefix("GREAT_PERSON_CLASS_"))
            .filter(|kind| !kind.is_empty())
            .map(str::to_ascii_lowercase)
            .or_else(|| {
                unit.kind
                    .strip_prefix("UNIT_GREAT_")
                    .filter(|kind| !kind.is_empty())
                    .map(str::to_ascii_lowercase)
            });
        let Some(kind) = kind else {
            let issue = format!("great_person_unit_class:{}", unit.kind);
            if !unmapped.contains(&issue) {
                unmapped.push(issue);
            }
            continue;
        };

        let required_district = person.required_district.as_deref().and_then(|required| {
            if required.eq_ignore_ascii_case("DISTRICT_CITY_CENTER") {
                return Some("city_center".to_string());
            }
            let district = civvis_node_name(&game.rules.districts, required, "DISTRICT_");
            if district.is_none() {
                let issue = format!("great_person_unit_district:{required}");
                if !unmapped.contains(&issue) {
                    unmapped.push(issue);
                }
            }
            district.map(|district| {
                game.district_family(crate::name::Name::new(&district))
                    .to_string()
            })
        });
        let required_missing_building = person
            .required_missing_building
            .as_deref()
            .filter(|required| !required.trim().is_empty())
            .and_then(|required| {
                let building = civvis_node_name(&game.rules.buildings, required, "BUILDING_");
                if building.is_none() {
                    let issue = format!("great_person_unit_building:{required}");
                    if !unmapped.contains(&issue) {
                        unmapped.push(issue);
                    }
                }
                building
            });
        let required_great_work = person
            .required_great_work
            .as_deref()
            .filter(|required| !required.trim().is_empty())
            .and_then(|required| {
                let work = great_person_required_work_kind(required);
                if work.is_none() {
                    let issue = format!("great_person_unit_work:{required}");
                    if !unmapped.contains(&issue) {
                        unmapped.push(issue);
                    }
                }
                work.map(str::to_string)
            });
        let individual = person
            .individual
            .as_deref()
            .and_then(|individual| individual.strip_prefix("GREAT_PERSON_INDIVIDUAL_"))
            .filter(|individual| !individual.is_empty())
            .map(str::to_ascii_lowercase);
        needs.push(crate::game::LiveGreatPersonActivationNeed {
            kind,
            individual,
            required_district,
            required_missing_building,
            required_great_work,
        });
    }
    game.players[0].live_great_person_activation_needs = needs;
}

/// The person a live offer names, as the roster spells them. Rembrandt is the
/// one of its 202 people whom the two spell differently.
fn live_individual(offer: &StateGreatPersonOffer) -> Option<String> {
    let individual = offer.individual.as_deref()?.trim();
    let name = individual
        .strip_prefix("GREAT_PERSON_INDIVIDUAL_")
        .unwrap_or(individual)
        .to_ascii_lowercase();
    match name.as_str() {
        "" => None,
        "rembrandt_van_rijn" => Some("rembrandt".to_string()),
        _ => Some(name),
    }
}

/// Civ VI exports `i32::MAX` (`2_147_483_647`) for `patron_gold` /
/// `patron_faith` once the local player has already passed the currently
/// offered Great Person of that class.
const LIVE_GP_PASSED_COST_SENTINEL: f64 = 2_000_000_000.0;

fn apply_live_great_person_offer_blockers(
    game: &mut crate::game::Game,
    state: &StateSnapshot,
    unmapped: &mut Vec<String>,
) {
    let mut blockers = BTreeMap::new();
    let mut individuals = BTreeMap::new();
    let mut passed = BTreeSet::new();
    let Some(offers) = state.great_person_offers.as_ref() else {
        // A persistent mirror may have received this field last turn from a
        // newer mod and omit it after a rollback. Never keep a stale live-only
        // refusal alive when the current host frame no longer knows it.
        game.players[0].live_great_person_offers = None;
        game.players[0].live_great_person_offer_individuals.clear();
        game.players[0].live_great_person_offer_blockers.clear();
        game.players[0].live_great_person_offer_passed.clear();
        return;
    };
    let mut offered_classes = BTreeSet::new();

    for (class, offer) in offers {
        let Some(kind) = class
            .strip_prefix("GREAT_PERSON_CLASS_")
            .filter(|kind| !kind.is_empty())
            .map(str::to_ascii_lowercase)
        else {
            let issue = format!("great_person_offer_class:{class}");
            if !unmapped.contains(&issue) {
                unmapped.push(issue);
            }
            continue;
        };
        offered_classes.insert(kind.clone());
        if let Some(individual) = live_individual(offer) {
            individuals.insert(kind.clone(), individual);
        }
        if offer
            .patron_gold
            .is_some_and(|cost| cost >= LIVE_GP_PASSED_COST_SENTINEL)
            || offer
                .patron_faith
                .is_some_and(|cost| cost >= LIVE_GP_PASSED_COST_SENTINEL)
        {
            passed.insert(kind.clone());
        }
        let mut reasons = Vec::new();

        if let Some(required_district) = offer
            .required_district
            .as_deref()
            .filter(|district| !district.trim().is_empty())
        {
            // Check the exact host name first. This covers
            // `DISTRICT_CITY_CENTER`, which CIVVIS deliberately does not store
            // in `City::districts` because every city already owns one. Then
            // compare CIVVIS district families so a unique like Russia's
            // Lavra satisfies Firaxis's `DISTRICT_HOLY_SITE` prerequisite
            // without pretending the two literal names are equal.
            let required_family =
                civvis_node_name(&game.rules.districts, required_district, "DISTRICT_")
                    .map(|district| game.district_family(crate::name::Name::new(&district)));
            let active = (required_district.eq_ignore_ascii_case("DISTRICT_CITY_CENTER")
                && !state.cities.is_empty())
                || state.cities.iter().any(|city| {
                    city.districts.iter().any(|district| {
                        if !district.complete || district.pillaged {
                            return false;
                        }
                        district.kind.eq_ignore_ascii_case(required_district)
                            || required_family.is_some_and(|family| {
                                civvis_node_name(&game.rules.districts, &district.kind, "DISTRICT_")
                                    .is_some_and(|district| {
                                        game.district_family(crate::name::Name::new(&district))
                                            == family
                                    })
                            })
                    })
                });
            if !active {
                if required_family.is_none() {
                    let issue = format!("great_person_offer_district:{required_district}");
                    if !unmapped.contains(&issue) {
                        unmapped.push(issue);
                    }
                }
                reasons.push(format!("requires an active {required_district}"));
            }
        }

        if let Some(required_missing_building) = offer
            .required_missing_building
            .as_deref()
            .filter(|building| !building.trim().is_empty())
        {
            match civvis_node_name(
                &game.rules.buildings,
                required_missing_building,
                "BUILDING_",
            ) {
                Some(required_building) => {
                    // Base/Assets/Gameplay/Data/GreatPeople_Engineers.xml:27
                    // (`GREAT_PERSON_INDIVIDUAL_JAMES_OF_ST_GEORGE`,
                    // `ActionRequiresMissingBuildingType="BUILDING_CASTLE"`):
                    // activation only requires at least one city without the
                    // building, not every city in the empire missing it.
                    let missing = state.cities.iter().any(|city| {
                        !city.buildings.iter().any(|building| {
                            civvis_node_name(&game.rules.buildings, building, "BUILDING_")
                                .is_some_and(|building| {
                                    game.building_is_family(
                                        crate::name::Name::new(&building),
                                        crate::name::Name::new(&required_building),
                                    )
                                })
                        })
                    });
                    if !missing {
                        reasons.push(format!(
                            "requires a city without {required_missing_building}"
                        ));
                    }
                }
                None => {
                    let issue = format!("great_person_offer_building:{required_missing_building}");
                    if !unmapped.contains(&issue) {
                        unmapped.push(issue);
                    }
                    reasons.push(format!(
                        "requires an unmapped missing building {required_missing_building}"
                    ));
                }
            }
        }

        if let Some(required_great_work) = offer
            .required_great_work
            .as_deref()
            .filter(|work| !work.trim().is_empty())
        {
            match great_person_required_work_kind(required_great_work) {
                Some(work) if live_great_work_offer_has_capacity(game, 0, work) => {}
                Some(work) => reasons.push(format!("requires an open {work} Great Work slot")),
                None => {
                    let issue = format!("great_person_offer_work:{required_great_work}");
                    if !unmapped.contains(&issue) {
                        unmapped.push(issue);
                    }
                    reasons.push(format!(
                        "requires an unmapped Great Work object {required_great_work}"
                    ));
                }
            }
        }

        if !reasons.is_empty() {
            let individual = offer
                .individual
                .as_deref()
                .filter(|individual| !individual.trim().is_empty())
                .unwrap_or(class);
            blockers.insert(
                kind,
                format!("the live {individual} offer {}", reasons.join("; ")),
            );
        }
    }
    game.players[0].live_great_person_offers = Some(offered_classes);
    game.players[0].live_great_person_offer_individuals = individuals;
    game.players[0].live_great_person_offer_blockers = blockers;
    game.players[0].live_great_person_offer_passed = passed;
}

#[cfg(test)]
mod missing_building_tests {
    use super::*;
    use crate::game::Game;

    #[cfg(any())]
    fn required_missing_building_allows_activation_when_any_city_lacks_it() {
        let mut game = Game::new_full(2, 16, 12, 9101, 250, 0, false);
        let mut offers = BTreeMap::new();
        offers.insert(
            "GREAT_PERSON_CLASS_ENGINEER".to_string(),
            StateGreatPersonOffer {
                individual: Some("GREAT_PERSON_INDIVIDUAL_JAMES_OF_ST_GEORGE".to_string()),
                required_district: Some("DISTRICT_CITY_CENTER".to_string()),
                required_missing_building: Some("BUILDING_CASTLE".to_string()),
                required_great_work: None,
                ..Default::default()
            },
        );
        let city = |id: i64, castle: bool| StateCity {
            id,
            name: format!("City{id}"),
            x: id as i32,
            y: 2,
            pop: 4,
            buildings: if castle {
                vec!["BUILDING_CASTLE".to_string()]
            } else {
                Vec::new()
            },
            ..Default::default()
        };
        let state = StateSnapshot {
            turn: 100,
            cities: vec![city(1, true), city(2, false)],
            great_person_offers: Some(offers.clone()),
            ..Default::default()
        };
        let mut unmapped = Vec::new();
        apply_live_great_person_offer_blockers(&mut game, &state, &mut unmapped);
        assert!(
            game.live_great_person_offer_blocker(0, "engineer")
                .is_none(),
            "one city without BUILDING_CASTLE satisfies ActionRequiresMissingBuildingType"
        );

        let all_built = StateSnapshot {
            turn: 100,
            cities: vec![city(1, true), city(2, true)],
            great_person_offers: Some(offers),
            ..Default::default()
        };
        apply_live_great_person_offer_blockers(&mut game, &all_built, &mut unmapped);
        assert!(
            game.live_great_person_offer_blocker(0, "engineer")
                .is_some_and(|reason| reason.contains("BUILDING_CASTLE")),
            "when every city already has BUILDING_CASTLE, James of St. George is blocked"
        );
    }

    /// The rivals' points reach the board under CIVVIS's class names, and an
    /// export without them clears what an earlier frame said.
    #[cfg(any())]
    fn the_rivals_points_are_carried_and_an_older_export_clears_them() {
        let mut game = Game::new_full(2, 20, 12, 7, 200, 0, false);
        let mut unmapped = Vec::new();
        let banks = vec![[210.0, 8.0], [0.0, 2.5]];
        let state = StateSnapshot {
            great_person_rival_points: Some(BTreeMap::from([(
                "GREAT_PERSON_CLASS_SCIENTIST".to_string(),
                banks.clone(),
            )])),
            ..Default::default()
        };
        apply_great_person_points(&mut game, &state, &mut unmapped);
        let carried = game.players[0].live_great_person_rival_points.clone();
        assert_eq!(
            carried,
            Some(BTreeMap::from([("scientist".to_string(), banks)]))
        );
        apply_great_person_points(&mut game, &StateSnapshot::default(), &mut unmapped);
        assert_eq!(game.players[0].live_great_person_rival_points, None);
    }

    #[cfg(any())]
    fn apply_great_person_points_places_live_named_offer_and_keeps_legacy_fallback() {
        let mut game = Game::new_full(2, 16, 12, 9102, 250, 0, false);
        let engine_scientist = game
            .current_great_person("scientist")
            .unwrap()
            .0
            .to_string();
        let engine_engineer = game.current_great_person("engineer").unwrap().0.to_string();

        let mut costs = BTreeMap::new();
        costs.insert("GREAT_PERSON_CLASS_SCIENTIST".to_string(), 1_420.0);
        costs.insert("GREAT_PERSON_CLASS_ENGINEER".to_string(), 310.0);
        let mut offers = BTreeMap::new();
        offers.insert(
            "GREAT_PERSON_CLASS_SCIENTIST".to_string(),
            StateGreatPersonOffer {
                individual: Some("GREAT_PERSON_INDIVIDUAL_CARL_SAGAN".to_string()),
                required_district: Some("DISTRICT_SPACEPORT".to_string()),
                required_missing_building: None,
                required_great_work: None,
                ..Default::default()
            },
        );
        // Engineer has no offer entry (older export): should price the engine's own draw.
        let state = StateSnapshot {
            turn: 180,
            great_person_costs: Some(costs),
            great_person_offers: Some(offers),
            ..Default::default()
        };
        let mut unmapped = Vec::new();
        apply_great_person_points(&mut game, &state, &mut unmapped);

        assert_eq!(
            game.current_great_person("scientist").map(|(id, _)| id),
            Some("carl_sagan")
        );
        assert_eq!(game.gp_cost(0, "scientist"), 1_420.0);
        assert!(
            !game
                .great_person_offer_costs
                .contains_key(&engine_scientist),
            "replacing the live Scientist offer must drop the engine's prior unretired draw"
        );
        assert_eq!(
            game.current_great_person("engineer").map(|(id, _)| id),
            Some(engine_engineer.as_str())
        );
        assert_eq!(game.gp_cost(0, "engineer"), 310.0);
    }

    /// Rembrandt was on offer in 17 of 60 recorded games.
    #[cfg(any())]
    fn the_live_board_knows_rembrandt_by_the_games_name() {
        let mut game = Game::new_full(2, 16, 12, 9103, 250, 0, false);
        let artist = "GREAT_PERSON_CLASS_ARTIST".to_string();
        let state = StateSnapshot {
            turn: 120,
            great_person_costs: Some(BTreeMap::from([(artist.clone(), 420.0)])),
            great_person_offers: Some(BTreeMap::from([(
                artist,
                StateGreatPersonOffer {
                    individual: Some("GREAT_PERSON_INDIVIDUAL_REMBRANDT_VAN_RIJN".to_string()),
                    required_district: None,
                    required_missing_building: None,
                    required_great_work: None,
                    ..Default::default()
                },
            )])),
            ..Default::default()
        };
        apply_great_person_points(&mut game, &state, &mut Vec::new());
        assert_eq!(
            game.current_great_person("artist").map(|(id, _)| id),
            Some("rembrandt")
        );
        assert_eq!(game.gp_cost(0, "artist"), 420.0);
        assert_eq!(
            game.live_great_person_offer_individual(0, "artist"),
            Some("rembrandt")
        );
    }

    /// Series 3 Game 5 p5 Khmer t189->t190 & p3 Gaul t192 (97 refused
    /// `gp_pass_not_due` orders): after passing Mary Leakey, Civ VI reports
    /// `patron_gold = 2147483647` / `patron_faith = 2147483647` (`i32::MAX`)
    /// for that class while finite quotes stay on every other class.
    #[cfg(any())]
    fn already_passed_live_offer_is_tracked_per_class_and_clears_on_replacement() {
        let mut game = Game::new_full(2, 16, 12, 9104, 250, 0, false);
        let scientist = "GREAT_PERSON_CLASS_SCIENTIST".to_string();
        let engineer = "GREAT_PERSON_CLASS_ENGINEER".to_string();
        let passed_state = StateSnapshot {
            turn: 190,
            great_person_costs: Some(BTreeMap::from([
                (scientist.clone(), 668.0),
                (engineer.clone(), 835.0),
            ])),
            great_person_offers: Some(BTreeMap::from([
                (
                    scientist.clone(),
                    StateGreatPersonOffer {
                        individual: Some("GREAT_PERSON_INDIVIDUAL_MARY_LEAKEY".to_string()),
                        patron_gold: Some(2_147_483_647.0),
                        patron_faith: Some(2_147_483_647.0),
                        ..Default::default()
                    },
                ),
                (
                    engineer.clone(),
                    StateGreatPersonOffer {
                        individual: Some("GREAT_PERSON_INDIVIDUAL_JOHN_A_ROEBLING".to_string()),
                        patron_gold: Some(200.0),
                        patron_faith: Some(150.0),
                        ..Default::default()
                    },
                ),
            ])),
            ..Default::default()
        };
        apply_great_person_points(&mut game, &passed_state, &mut Vec::new());
        assert!(game.live_great_person_offer_passed(0, "scientist"));
        assert!(!game.live_great_person_offer_passed(0, "engineer"));
        assert_eq!(
            game.live_great_person_offer_individual(0, "scientist"),
            Some("mary_leakey")
        );
        assert_eq!(
            game.great_person_patronage_price(0, "scientist", "gold"),
            None
        );

        let fresh_state = StateSnapshot {
            turn: 195,
            great_person_costs: Some(BTreeMap::from([(scientist.clone(), 835.0)])),
            great_person_offers: Some(BTreeMap::from([(
                scientist,
                StateGreatPersonOffer {
                    individual: Some("GREAT_PERSON_INDIVIDUAL_CARL_SAGAN".to_string()),
                    patron_gold: Some(1200.0),
                    patron_faith: Some(800.0),
                    ..Default::default()
                },
            )])),
            ..Default::default()
        };
        apply_great_person_points(&mut game, &fresh_state, &mut Vec::new());
        assert!(!game.live_great_person_offer_passed(0, "scientist"));

        let omitted = StateSnapshot {
            turn: 196,
            ..Default::default()
        };
        apply_great_person_points(&mut game, &omitted, &mut Vec::new());
        assert!(!game.live_great_person_offer_passed(0, "scientist"));
    }
}
