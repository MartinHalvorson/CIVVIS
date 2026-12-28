//! What an observation tells a civilization of itself.

use super::*;

/// The document's `me`: the seat's own treasury, research, government,
/// diplomacy and holdings, as only it or a spectator of it is told them.
pub(super) fn own_empire(viewer: &Viewer) -> Value {
    let Viewer {
        g, pid, omniscient, ..
    } = *viewer;
    let p = viewer.player();
    let (monopoly_gold, monopoly_tourism) = g.monopoly_bonuses(pid);
    let exoplanet_target = g.exoplanet_target(pid);
    let [tech_change, civic_change] = g.study_price_changes();
    let favor_per_turn = if p.is_major() {
        g.favor_per_turn(pid)
    } else {
        0.0
    };
    let gpp_per_turn: BTreeMap<String, f64> = g
        .great_person_points_per_turn(pid)
        .into_iter()
        .map(|(kind, points)| (kind, round1(points)))
        .collect();
    json!({
        "team": p.team,
        "gold": round1(p.gold), "faith": round1(p.faith),
        "gold_per_turn": round1(p.gold_per_turn),
        "bankruptcy_amenity_penalty": p.bankruptcy_amenity_penalty,
        "techs": p.techs, "research": p.research,
        "research_progress": round1(p.research_progress),
        // A spectator watches from above the world rather than inside it,
        // so it is never the party that has to find north.
        "found_north": omniscient || p.techs.contains(&Name::new(NORTH_TECH)),
        "north_tech": NORTH_TECH,
        // Whether this people's knowledge has ever run the whole way round
        // the world, which is how a civilization finds out that it does
        // come back on itself and how far round it is. Until then their
        // chart is an open sheet that stops where they have stopped, and
        // the world does not helpfully repeat past the edge of it. A
        // spectator is not living in the world and is told at once.
        "went_around": omniscient || p.went_around,
        // The same arrangement one step further out: a spectator is above
        // the world rather than on it, so it was never in any doubt about
        // the shape of the thing or about what else is out there.
        "knows_globe": omniscient || knows_globe(p),
        "globe_techs": GLOBE_TECHS,
        "globe_great_person": GLOBE_GREAT_PERSON,
        // The middle rung: the outer system, and the neighbourhood with
        // real distances on it. Reported the same way and for the same
        // reason as the two either side of it.
        "sees_outer_system": omniscient || sees_outer_system(p),
        "outer_system_techs": OUTER_SYSTEM_TECHS,
        "outer_system_great_person": OUTER_SYSTEM_GREAT_PERSON,
        "sees_exoplanet": omniscient || p.science_projects.contains(EXOPLANET_EYE),
        "exoplanet_eye": EXOPLANET_EYE,
        // What waits on each technology and civic not under study: its boost,
        // and what was put into it before the player turned to another.
        "banked_study": banked_study(g, pid),
        "study_price_change": { "techs": tech_change, "civics": civic_change },
        "civics": p.civics, "civic": p.civic,
        "civic_progress": round1(p.civic_progress),
        "government": p.government,
        "anarchy_turns": p.anarchy_turns,
        "pending_government": p.pending_government,
        "past_governments": p.past_governments,
        "influence": round1(p.influence),
        "envoys_free": p.envoys_free,
        "envoys": p.envoys,
        // What each met city-state is asking this civilization for, and
        // the Envoy it pays. Per pair: a rival's quest from the same
        // city-state is its own business.
        "city_state_quests": p.quests.iter().map(|(minor, quest)| {
            serde_json::json!({
                "city_state": minor,
                "kind": quest.kind,
                "target": quest.target,
                "name": Game::quest_name(&quest.kind),
                "description": g.quest_description(quest),
            })
        }).collect::<Vec<_>>(),
        "diplomatic_favor": round1(p.diplomatic_favor),
        "favor_per_turn": round1(favor_per_turn),
        "power_fuel_consumed": p.power_fuel_consumed,
        "co2_emissions": round1(p.co2_emissions),
        "global_co2": round1(g.global_co2_emissions()),
        "trade_capacity": g.trade_capacity(pid),
        "gpp": p.gpp,
        "gpp_per_turn": gpp_per_turn,
        // The kinds it can have no more of, whose points come in as Faith.
        "gpp_as_faith": p.gpp.keys().filter(|kind| !g.great_person_class_earnable(pid, kind)).collect::<Vec<_>>(),
        "gp_claimed": p.gp_claimed,
        // Which named person each kind is currently offering, and what it
        // costs. This is a world fact — it depends on who every other
        // civilization has retired — so a client cannot derive it, and
        // without it a Great People screen can only say "a Great
        // Merchant" where Civ 6 says "Marco Polo, 60 Faith".
        "great_person_offers": p.gpp.keys()
            .filter_map(|kind| {
                let (id, spec) = g.current_great_person(kind)?;
                Some((kind.clone(), json!({
                    "id": id,
                    "name": spec.name,
                    "era": spec.era,
                    "points": round1(g.gp_cost(pid, kind)),
                    "gold": g.great_person_patronage_price(pid, kind, "gold").map(round1),
                    "faith": g.great_person_patronage_price(pid, kind, "faith").map(round1),
                    "effects": spec.effects.keys().collect::<Vec<_>>(),
                    "pass": g.great_person_pass_price(pid, kind),
                    // Enough points is not always enough: a Great
                    // Scientist wants a Campus, a Great Writer wants an
                    // open Great Work slot. Say which, or the card reads
                    // as broken.
                    "blocked": g.great_person_blocker(pid, kind),
                })))
            })
            .collect::<serde_json::Map<_, _>>(),
        "great_people": p.great_people,
        // Every Great Work this empire holds, as the piece it is — kind,
        // the era it was made in, who made it — so the Great Works
        // screen can say what the collection is rather than how big.
        "great_work_pieces": p.great_work_pieces,
        "era_score": p.era_score,
        "normal_age_threshold": p.normal_age_threshold,
        "golden_age_threshold": p.golden_age_threshold,
        "dedications": p.dedications,
        "dedication_choices": p.dedication_choices,
        "available_dedications": g.available_dedications(pid),
        "governors": p.governors,
        "governor_roster": p.governor_roster,
        "governor_titles": g.governor_titles(pid),
        "governor_titles_available": g.governor_titles_available(pid),
        "dvp": p.dvp,
        "grievances": p.grievances,
        "denounced_until": p.denounced_until,
        "denounced_since": p.denounced_since,
        "friends_until": p.friends_until,
        "open_borders_until": p.open_borders_until,
        "alliances": p.alliances,
        "diplomatic_missions": p.diplomatic_missions,
        "promises": p.promises,
        "diplomatic_incidents": p.diplomatic_incidents,
        "broken_promises_until": p.broken_promises_until,
        "age": p.age,
        "tourism": round1(p.tourism_lifetime),
        "religious_tourism": round1(p.religious_tourism_lifetime),
        "tourism_pressure": g.players.iter()
            .filter(|target| target.id != pid && target.is_major())
            .map(|target| (target.id.to_string(), round1(g.tourism_pressure_against(pid, target.id))))
            .collect::<BTreeMap<_, _>>(),
        "monopoly_gold_per_turn": round1(monopoly_gold),
        "monopoly_tourism_pct": round1(monopoly_tourism),
        "secret_society": p.secret_society,
        "domestic_tourists": g.domestic_tourists(pid),
        "foreign_tourists": g.foreign_tourists(pid),
        "science_projects": p.science_projects,
        "exoplanet_distance": round1(g.science_victory_points(pid)),
        "exoplanet_speed": round1(g.exoplanet_speed(pid)),
        // Which world this expedition is aimed at, and how much of the
        // neighbourhood this civilization has found. Before the launch the
        // target is what it *would* set out for, which is what makes the
        // survey legible while there is still time to deepen it.
        "exoplanet_target": exoplanet_target.id,
        "exoplanet_target_name": exoplanet_target.name,
        "exoplanet_target_ly": exoplanet_target.light_years,
        "exoplanet_launched": p.exoplanet_target.is_some(),
        "exoplanet_surveyed": g.exoplanet_survey(pid).len(),
        "exoplanet_roster": EXOPLANET_TARGETS.len(),
        // The Moon, in the Modified Future Era. The piles are one shared
        // body rather than this civilization's holdings, so they are
        // reported to everybody who can see the Moon at all — knowing how
        // much a rival has already taken out is most of what makes the
        // race a race. Empty in a classic game, where the Moon has no ore.
        "moon_deposits": g.moon_ores().iter()
            .map(|ore| json!({"id": ore, "left": round1(g.moon_deposit(ore))}))
            .collect::<Vec<_>>(),
        "mass_drivers": g.mass_drivers(pid),
        "mass_driver_site": p.mass_driver_site,
        "mass_driver_ore": p.mass_driver_ore,
        "mass_driver_shots": p.mass_driver_shots,
        "pantheon": p.pantheon,
        "religion": p.religion,
        "religion_beliefs": p.religion_beliefs,
        "borrowed_beliefs": p.borrowed_beliefs,
        "prophet_pending": p.prophet_pending,
        "routes": g.routes.iter().filter(|r| r.owner == pid)
            .map(|r| {
                // What it pays, as the offer of the same route said it.
                let pays = [r.origin, r.dest]
                    .iter()
                    .all(|city| g.cities.contains_key(city))
                    .then(|| tenths(&g.quoted_route_yields(pid, r.origin, r.dest)));
                json!({"origin": r.origin, "dest": r.dest, "ends": r.ends, "yields": pays})
            })
            .collect::<Vec<_>>(),
        "resources": g.rules.resources.iter()
            .filter(|(_, spec)| matches!(spec.class.as_str(), "luxury" | "strategic"))
            .filter(|(resource, _)| g.resource_visible_to(pid, resource))
            .map(|(resource, spec)| json!({
                "id": resource,
                "class": spec.class,
                "native": g.connected_resource_count(pid, resource),
                "available": g.resource_access_count(pid, resource),
                "controlled": (spec.class == "luxury")
                    .then(|| g.controlled_resource_count(pid, resource)),
                "stockpile": (spec.class == "strategic")
                    .then(|| round1(g.strategic_stockpile(pid, resource))),
                "capacity": (spec.class == "strategic")
                    .then(|| round1(g.strategic_stockpile_capacity(pid))),
                "per_turn": (spec.class == "strategic")
                    .then(|| round1(g.strategic_resource_rate(pid, resource))),
                "shortage": (spec.class == "strategic").then(|| {
                    p.strategic_resource_shortages
                        .get(resource)
                        .copied()
                        .unwrap_or(0)
                }),
            }))
            .collect::<Vec<_>>(),
        "policies": p.policies,
        "policy_slots": g.gov_slots(pid),
        "policy_change_cost": g.policy_change_cost(pid),
        "government_change_cost": g.government_change_cost(pid),
        "available_policies": g.available_policies(pid),
        "boosted_techs": p.boosted_techs,
        "boosted_civics": p.boosted_civics,
        "yields": tenths(&empire_output(g, pid)),
    })
}

/// The Science and Culture already paid toward each technology and civic that
/// is neither known nor under study.
fn banked_study(g: &Game, pid: usize) -> Value {
    let p = &g.players[pid];
    let techs: BTreeSet<Name> = p
        .boosted_techs
        .iter()
        .chain(p.banked_eurekas.keys())
        .copied()
        .collect();
    let civics: BTreeSet<Name> = p
        .boosted_civics
        .iter()
        .chain(p.banked_inspirations.keys())
        .copied()
        .collect();
    let techs: BTreeMap<&str, f64> = techs
        .iter()
        .filter(|node| !p.techs.contains(*node) && p.research.as_deref() != Some(node.as_str()))
        .map(|node| (node.as_str(), round1(g.banked_science(pid, *node))))
        .collect();
    let civics: BTreeMap<&str, f64> = civics
        .iter()
        .filter(|node| !p.civics.contains(*node) && p.civic.as_deref() != Some(node.as_str()))
        .map(|node| (node.as_str(), round1(g.banked_culture(pid, *node))))
        .collect();
    json!({ "techs": techs, "civics": civics })
}
