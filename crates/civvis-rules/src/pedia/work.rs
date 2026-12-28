//! City projects, what technologies and civics do themselves, and what a
//! resource is good for.

use super::effects::fill;
use super::{any_of, number, signed, title, title_in, Builder};
use crate::name::Name;
use crate::rules::{ProjectSpec, ResourceSpec, Rules, TechSpec};
use std::collections::BTreeMap;

type Facts = Vec<(String, String)>;

/// What a project's effect does. An empty sentence is an effect that the
/// project's own lines (`project_own_words`) already tell.
const PROJECT_WORDS: &[(&str, &str)] = &[
    ("religious_pressure_pct", "+{}% religious pressure from the city while it works on this"),
    ("citizen_loyalty_pressure",
     "Each Citizen here puts {} more Loyalty pressure on this city and those nearby while the city works on this"),
    ("completion_loyalty", "+{} Loyalty in the city when it is done"),
    ("amenity_while_active", "+{} Amenity in the city while it works on this"),
    ("nuclear_devices", "+{} Nuclear Device{s}"),
    ("thermonuclear_devices", "+{} Thermonuclear Device{s}"),
    ("diplomatic_favor", "+{} Diplomatic Favor"),
    ("co2_recaptured", "Takes {}K off the CO₂ you have given off"),
    ("culture_per_spare_luxury",
     "+{} Culture (at Standard speed) for every copy of a Luxury resource you have past the first, when it is done"),
    ("tourism_per_spare_luxury",
     "+{} Tourism toward every other civilization for each of those copies"),
    ("reactor_age_reset", ""),
    ("power_source_coal", ""),
    ("power_source_oil", ""),
    ("power_source_nuclear", ""),
];

/// What the engine does for one project alone.
fn project_own_words(id: &str) -> &'static [&'static str] {
    match id {
        "launch_earth_satellite" => &[
            "The first of four steps to a Science Victory",
            "Shows you the whole map",
        ],
        "launch_moon_landing" => &[
            "The second of four steps to a Science Victory",
            "Pays Culture equal to 10 turns of your Science",
        ],
        "launch_mars_colony" => &["The third of four steps to a Science Victory"],
        "exoplanet_expedition" => &[
            "The last of four steps to a Science Victory: a ship leaves for a planet around another star",
            "It has 50 light-years to go at Standard speed, and covers 1 a turn. You win when it arrives",
        ],
        "lagrange_laser_station" => &["Your ship to the exoplanet covers 1 light-year more each turn"],
        "terrestrial_laser_station" => &[
            "Your ship to the exoplanet covers 1 light-year more each turn, as long as this city has all the Power it needs",
            "The city needs 5 more Power for it",
        ],
        "manhattan_project" => &["Lets your cities build Nuclear Devices"],
        "operation_ivy" => &["Lets your cities build Thermonuclear Devices"],
        "convert_reactor_to_coal" => &["Turns the city's power plant into a Coal Power Plant"],
        "convert_reactor_to_oil" => &["Turns the city's power plant into an Oil Power Plant"],
        "convert_reactor_to_uranium" => &["Turns the city's power plant into a Nuclear Power Plant"],
        "recommission_reactor" => &[
            "The city's Nuclear Power Plant is as good as new, and mended if it was pillaged",
            "The older a plant is, the likelier it has an accident",
        ],
        "repair_outer_defenses" => &["Mends the walls of the city and of its Encampment"],
        "cothon_capital_move" => &["Moves your Palace here, and makes this city your Capital"],
        _ => &[],
    }
}

/// The engine offers the Encampment's own repair to no city: the project stays
/// in the rules for saves that have one in a queue.
fn is_offered(id: &str) -> bool {
    id != "repair_encampment"
}

/// The leader who alone runs a project (`ProjectSpec::leader`).
fn leader_name(leader: &str) -> &'static str {
    match leader {
        "LEADER_CATHERINE_DE_MEDICI_ALT" => "Catherine de Medici (Magnificence)",
        "LEADER_YONGLE" => "Yongle",
        _ => "One leader",
    }
}

/// The World Congress competition a project scores in.
fn competition(kind: &str) -> &'static str {
    match kind {
        "EMERGENCY_WORLD_GAMES" => "The World Games are on",
        "EMERGENCY_SPACE_STATION" => "The International Space Station competition is on",
        "EMERGENCY_CLIMATE_ACCORDS" => "The Climate Accords are on",
        _ => "Another civilization has an Aid Request open",
    }
}

/// "+10 Great Scientist points".
fn people_points(spec: &ProjectSpec) -> Option<String> {
    let (_, points) = spec.completion_gpp.first_key_value()?;
    let kinds: Vec<String> = spec
        .completion_gpp
        .iter()
        .map(|(kind, points)| format!("{} Great {}", signed(*points), title(kind)))
        .collect();
    let gain = match kinds.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => kinds.concat(),
    };
    Some(format!(
        "{gain} points when it is done, rising to {}{} as you gain technologies and civics",
        number(PROJECT_POINTS_GROW * points),
        if kinds.len() > 1 { " each" } else { "" }
    ))
}

/// How many times its first award a district project pays at the end of the
/// trees (`PointProgressionParam1`, 800 percent).
const PROJECT_POINTS_GROW: f64 = 8.0;

fn project_lines(id: &str, spec: &ProjectSpec) -> Vec<String> {
    let mut lines: Vec<String> = project_own_words(id)
        .iter()
        .map(|line| line.to_string())
        .collect();
    for (kind, percent) in &spec.ongoing_yields {
        lines.push(format!(
            "While the city works on this, it also earns {} equal to {}% of the Production it puts in",
            title(kind),
            number(*percent)
        ));
    }
    if spec.full_power_while_active {
        lines.push("While the city works on this, it has all the Power it needs".to_string());
    }
    lines.extend(people_points(spec));
    for (key, figure) in &spec.effects {
        let words = PROJECT_WORDS.iter().find(|(known, _)| known == key);
        match words {
            Some((_, "")) => {}
            Some((_, words)) => lines.push(fill(words, *figure, &|_| None)),
            None => lines.push(title(key)),
        }
    }
    for building in &spec.consumes_buildings {
        lines.push(format!("Takes down the city's {}", title(building)));
    }
    if spec.competition_score > 0.0 {
        lines.push(format!(
            "{} points in the competition",
            signed(spec.competition_score)
        ));
    }
    if spec.gold_to_the_target > 0.0 {
        lines.push(format!(
            "{} Gold for the player who asked for aid",
            signed(spec.gold_to_the_target)
        ));
    }
    lines
}

/// What every project does, a line for each thing. The city screen's list of
/// what to build prints these too.
pub fn project_words(rules: &Rules) -> BTreeMap<String, Vec<String>> {
    let offered = rules.projects.iter().filter(|(id, _)| is_offered(id));
    offered
        .map(|(id, spec)| (id.to_string(), project_lines(id, spec)))
        .collect()
}

fn project_cost(id: &str, spec: &ProjectSpec) -> String {
    if id == "repair_outer_defenses" {
        return "1 Production for every 10 points of damage to the walls".to_string();
    }
    let mut cost = format!("{} Production", number(spec.cost));
    if let Some(resource) = spec
        .requires_resource
        .as_ref()
        .filter(|_| spec.resource_cost > 0.0)
    {
        cost += &format!(" and {} {}", number(spec.resource_cost), title(resource));
    }
    if spec.cost_progression_max_pct > 100.0 {
        let most = number(spec.cost * spec.cost_progression_max_pct / 100.0);
        cost += &format!(", rising to {most} as you gain technologies and civics");
    }
    cost
}

pub(super) fn projects(rules: &Rules, b: &mut Builder) {
    for (id, spec) in rules.projects.iter().filter(|(id, _)| is_offered(id)) {
        let (gates, mut links) = super::gates(&spec.tech, &spec.civic);
        let mut facts = vec![("Cost".to_string(), project_cost(id, spec))];
        facts.extend(gates);
        let mut say = |label: &str, value: String| facts.push((label.to_string(), value));
        let districts: Vec<Name> = spec
            .district
            .iter()
            .chain(&spec.alternate_districts)
            .copied()
            .collect();
        if !districts.is_empty() {
            say("Requires", any_of(&districts));
            links.extend(districts.iter().map(|id| format!("districts/{id}")));
        }
        for building in spec
            .requires_buildings
            .iter()
            .chain(&spec.consumes_buildings)
        {
            say("Requires", title(building));
            links.push(format!("buildings/{building}"));
        }
        if id.starts_with("convert_reactor_to_") {
            say("Requires", "A power plant of another kind".to_string());
        }
        for earlier in &spec.requires {
            say("Requires", format!("{} done first", title(earlier)));
            links.push(format!("projects/{earlier}"));
        }
        if id == "repair_outer_defenses" {
            say("Requires", "No attack on the city for 3 turns".to_string());
        }
        let home = spec.district.and_then(|id| rules.districts.get(id));
        if let Some(civ) = home.and_then(|district| district.unique_to.as_ref()) {
            say("Only for", title(civ));
        }
        if let Some(leader) = spec.leader.as_deref() {
            say("Only for", leader_name(leader).to_string());
        }
        let mut hosts = spec.host_competition_kinds();
        if let Some(kind) = hosts.next() {
            say("Only while", competition(kind).to_string());
        }
        let often = if spec.repeatable {
            "As often as you like"
        } else {
            "Once for each player"
        };
        say("How often", often.to_string());
        for line in project_lines(id, spec) {
            say("Effect", line);
        }
        links.extend(
            (spec.requires_resource.iter()).map(|resource| format!("resources/{resource}")),
        );
        let space =
            spec.district.as_deref() == Some("spaceport") && !spec.requires_host_competition();
        let summary = match (space, spec.requires_host_competition()) {
            (true, _) => "City project for the space race",
            (_, true) => "City project for a World Congress competition",
            _ => "City project",
        };
        b.push("projects", id, summary, facts, links);
    }
}

/// The projects a district's city can work on.
pub(super) fn projects_of(rules: &Rules, district: &str) -> Vec<String> {
    let runs = |spec: &ProjectSpec| {
        let mut places = spec.district.iter().chain(&spec.alternate_districts);
        places.any(|place| place == district)
    };
    let offered = rules.projects.iter();
    offered
        .filter(|(id, spec)| is_offered(id) && runs(spec))
        .map(|(id, _)| format!("projects/{id}"))
        .collect()
}

/// What a technology or a civic does itself. `node/key` gives one node words of
/// its own, and an empty sentence is an effect said elsewhere on the page.
const TREE_WORDS: &[(&str, &str)] = &[
    // The page lists these by resource (`harvest_line`).
    ("harvest_farm_resources", ""),
    ("harvest_pasture_camp_resources", ""),
    ("harvest_copper", ""),
    ("harvest_bananas", ""),
    ("harvest_stone", ""),
    ("harvest_sea_resources", ""),
    ("chop_woods", "Builders can clear Woods"),
    ("chop_rainforest", "Builders can clear Rainforest"),
    ("clear_marsh", "Builders can clear Marsh"),
    ("plant_woods", "Builders can plant Woods"),
    ("hill_farms", "Farms can be built on Hills"),
    // Crossing water.
    ("shipbuilding/builder_embark", ""),
    ("shipbuilding/trader_embark", ""),
    ("builder_embark", "Builders can cross water near the coast"),
    ("trader_embark", "Traders can cross water near the coast"),
    ("land_unit_embark", "All your land units can cross water near the coast"),
    ("ocean_navigation", "Your ships, and your land units at sea, can cross Ocean"),
    ("naval_movement", "+{} Movement for your ships"),
    ("embarked_movement", "+{} Movement for your land units at sea"),
    ("airport_transfer",
     "Land units can fly from one Airport or Airstrip of yours to another"),
    // Improvements beyond a plain yield.
    ("great_wall_culture_adjacency", "+{} Culture on a Great Wall for each Great Wall beside it"),
    ("farm_pair_adjacency_food", "+{} Food on a Farm for every 2 Farms beside it"),
    ("farm_adjacency_food", "+{} Food on a Farm for each Farm beside it, no longer for every 2"),
    ("oil_improvement_production", "+{} Production on each Oil Well and Offshore Oil Rig"),
    ("improvement_culture_tourism", "Improvements bring Tourism equal to their Culture"),
    // War.
    ("flanking_support",
     "When you attack, +2 Combat Strength for each other unit of yours beside the target. When you are attacked, +2 for each unit of yours beside the defender"),
    ("corps_fleets", "Two units of the same kind can join into a Corps, or a Fleet at sea"),
    ("armies_armadas", "Three units of the same kind can join into an Army, or an Armada at sea"),
    ("unit_co2_reduction_pct", "Your units give off {}% less CO₂"),
    ("gdr_air_defense", ""),
    ("gdr_full_wall_damage", ""),
    ("gdr_anti_air_strength", "+{} Anti-Air Strength for Giant Death Robots"),
    ("gdr_ranged_vs_district",
     "+{} Ranged Strength for Giant Death Robots against cities and Encampments, and full damage to walls"),
    ("gdr_movement", "+{} Movement for Giant Death Robots"),
    ("gdr_armor", "+{} Combat Strength for Giant Death Robots when they are attacked"),
    // Dealing with others.
    ("open_borders",
     "Other civilizations' units can enter your land only with your leave: you can trade Open Borders"),
    ("diplomatic_visibility", "+{} level of Diplomatic Visibility with every civilization you know"),
    ("free_envoys", "+{} Envoy{s}"),
    ("spy_capacity", "You can have {} more Spy"),
    ("trade_route_capacity", "You can run {} more Trade Route"),
    ("diplomatic_victory_points", "+{} Diplomatic Victory Point{s}"),
    // Tourism.
    ("tourism_pct", "+{}% Tourism"),
    ("writing_tourism_pct", "+{}% Tourism from Great Works of Writing"),
    ("wall_tourism", "Your walls bring Tourism"),
    ("incoming_religious_tourism_pct",
     "Religious Tourism from other civilizations works {}% less on you"),
    ("national_parks", "Naturalists can create National Parks"),
    // The space race, and what comes after the last node.
    ("laser_station_projects",
     "Your Spaceports can build laser stations, which speed up your ship to the exoplanet"),
    ("project_production_pct_per_completion",
     "+{}% Production toward city projects each time you complete it"),
    ("governor_titles_per_completion", "+{} Governor Title{s} each time you complete it"),
    ("diplomatic_favor_per_completion", "+{} Diplomatic Favor each time you complete it"),
];

/// What the engine asks a node for by name.
fn tree_own_words(id: &str) -> &'static [&'static str] {
    match id {
        "foreign_trade" => &["You can agree on a Joint War with another civilization that has this civic"],
        "early_empire" => &["You can declare a Retribution War on a civilization that broke a promise to you, at least 5 turns after you denounce it, or at once if it denounced you"],
        "defensive_tactics" => &[
            "You can declare a Reconquest War on a civilization that holds a city you founded, at least 5 turns after you denounce it, or at once if it denounced you",
            "You can declare a Protectorate War on a civilization at war with a city-state you are Suzerain of, as soon as either of you has denounced the other",
        ],
        "civil_service" => &["You can form Alliances with civilizations that also have this civic"],
        "diplomatic_service" => &[
            "You send Resident Embassies instead of Delegations",
            "You can declare a Holy War on a civilization whose religion took over a city of yours, at least 5 turns after you denounce it, or at once if it denounced you",
            "You can declare a Liberation War on a civilization that holds a city founded by a friend or an ally of yours, at least 5 turns after you denounce it, or at once if it denounced you",
        ],
        "nationalism" => &["You can declare a Colonial War on a civilization two or more eras behind you, at least 5 turns after you denounce it, or at once if it denounced you"],
        "mobilization" => &["You can declare a Territorial War on a civilization when two of your cities are each within 10 tiles of a city of its own, at least 5 turns after you denounce it, or at once if it denounced you"],
        "ideology" => &["You can declare an Ideological War on a civilization when you both have a tier 3 government and not the same one, at least 5 turns after you denounce it, or at once if it denounced you"],
        _ => &[],
    }
}

fn tree_effect_words(rules: &Rules, node: &str, key: &str, figure: f64) -> String {
    if key == "railroad_iron_only" {
        return "Military Engineers can lay railroads, for 1 Iron a tile".to_string();
    }
    let own = format!("{node}/{key}");
    let known = |wanted: &str| TREE_WORDS.iter().find(|(known, _)| *known == wanted);
    if let Some((_, words)) = known(&own).or_else(|| known(key)) {
        return fill(words, figure.abs(), &|_| None);
    }
    if key == "urban_defenses" {
        return format!(
            "All your cities get walls with {} hit points, even with none built. Battering Rams and Siege Towers no longer help against them",
            number(rules.abilities.steel_unlock_urban_defenses)
        );
    }
    // The rest are a yield on an improvement, such as `mine_production`.
    let place = key.rsplit_once('_').filter(|(place, gain)| {
        super::land::YIELDS.contains(gain) && rules.improvements.contains_key(*place)
    });
    match place {
        Some(("fishing_boats", gain)) => {
            format!(
                "{} {} on each tile with Fishing Boats",
                signed(figure),
                title(gain)
            )
        }
        Some((place, gain)) => format!(
            "{} {} on each {}",
            signed(figure),
            title(gain),
            title(place)
        ),
        None => title(key),
    }
}

/// What a technology or a civic does itself, by effect, in the order the page
/// says it. The keys of what has no effect of its own are `own_1`, `own_2`.
fn tree_lines(rules: &Rules, id: &str, spec: &TechSpec) -> Vec<(String, String)> {
    let mut lines = Vec::new();
    for (key, figure) in &spec.effects {
        let words = tree_effect_words(rules, id, key, *figure);
        if !words.is_empty() && *figure != 0.0 {
            lines.push((key.clone(), words));
        }
    }
    let repeats = spec.effects.contains_key("governor_titles_per_completion");
    if spec.governor_title > 0 && !repeats {
        let s = if spec.governor_title == 1 { "" } else { "s" };
        lines.push((
            "governor_title".to_string(),
            format!("+{} Governor Title{s}", spec.governor_title),
        ));
    }
    for (place, words) in tree_own_words(id).iter().enumerate() {
        lines.push((format!("own_{}", place + 1), words.to_string()));
    }
    if id == "steam_power" && !rules.railroad_iron_only() {
        lines.push((
            "own_1".to_string(),
            "Military Engineers can lay railroads, for 1 Iron and 1 Coal a tile".to_string(),
        ));
    }
    lines
}

/// The bonus resources a Builder can harvest from this node on.
fn harvest_line(rules: &Rules, id: &str) -> Option<String> {
    let names: Vec<String> = rules
        .resources
        .iter()
        .filter(|(_, spec)| {
            let harvest = spec.harvest.as_ref();
            harvest.is_some_and(|harvest| harvest.tech.as_deref() == Some(id))
        })
        .map(|(resource, _)| title(resource))
        .collect();
    let (last, rest) = names.split_last()?;
    let names = if rest.is_empty() {
        last.clone()
    } else {
        format!("{} and {last}", rest.join(", "))
    };
    Some(format!(
        "Builders can harvest {names}: a payment at once, and the resource is gone"
    ))
}

/// Every line of the page of a technology or a civic, after what it unlocks.
pub(super) fn tree_facts(rules: &Rules, id: &str, spec: &TechSpec) -> Facts {
    let mut facts: Facts = tree_lines(rules, id, spec)
        .into_iter()
        .map(|(_, words)| ("Effect".to_string(), words))
        .collect();
    if let Some(line) = harvest_line(rules, id) {
        facts.push(("Effect".to_string(), line));
    }
    if spec.repeatable {
        facts.push(("How often".to_string(), "As often as you like".to_string()));
    }
    facts
}

/// The same sentences by node and effect, for the marks on the tree screens.
pub fn tree_words(rules: &Rules) -> BTreeMap<String, BTreeMap<String, String>> {
    let mut words = BTreeMap::new();
    for catalogue in [&rules.techs, &rules.civics] {
        for (id, spec) in catalogue {
            let mut lines: BTreeMap<String, String> =
                tree_lines(rules, id, spec).into_iter().collect();
            if let Some(line) = harvest_line(rules, id) {
                let keys = spec
                    .effects
                    .keys()
                    .filter(|key| key.starts_with("harvest_"));
                for key in keys {
                    lines.insert(key.clone(), line.clone());
                }
            }
            if !lines.is_empty() {
                words.insert(id.to_string(), lines);
            }
        }
    }
    words
}

/// Where a resource is found, and what having it brings.
pub(super) fn resource_facts(id: &str, spec: &ResourceSpec) -> Facts {
    let mut facts: Facts = Vec::new();
    let mut say = |label: &str, value: String| facts.push((label.to_string(), value));
    // The three kinds of Floodplains, where it lies on all of them, are one.
    let floodplains = |id: &str| id.ends_with("floodplains");
    let on_every_kind = spec.feature.iter().filter(|id| floodplains(id)).count() == 3;
    let mut ground: Vec<String> = Vec::new();
    if let Some(hills) = &spec.hill_terrain {
        for id in &spec.terrain {
            ground.push(if hills.contains(id) {
                title(id)
            } else {
                format!("flat {}", title(id))
            });
        }
        for id in hills.iter().filter(|id| !spec.terrain.contains(id)) {
            ground.push(format!("{} Hills", title(id)));
        }
    }
    for id in spec
        .terrain
        .iter()
        .filter(|_| spec.hill_terrain.is_none())
        .chain(&spec.feature)
    {
        let name = if on_every_kind && floodplains(id) {
            "Floodplains".to_string()
        } else {
            title(id)
        };
        if !ground.contains(&name) {
            ground.push(name);
        }
    }
    if spec.class == "artifact" {
        say(
            "Effect",
            "An Archaeologist can dig an Artifact out of it, for a museum".to_string(),
        );
    } else if ground.is_empty() {
        say(
            "Found on",
            "Nowhere: only a Great Merchant brings it".to_string(),
        );
    } else {
        let land = match spec.hills {
            Some(true) => ". Only on Hills",
            Some(false) => ". Never on Hills",
            None => "",
        };
        say("Found on", format!("{}{land}", ground.join(", ")));
    }
    match spec.class.as_str() {
        "luxury" => {
            let cities = if id == "perfume" { 6 } else { 4 };
            let once = if ground.is_empty() {
                ""
            } else {
                ", once you have improved it or traded for it"
            };
            say(
                "Effect",
                format!("+1 Amenity in {cities} of your cities, those that need it most{once}"),
            );
            say(
                "Effect",
                "A second one of the same kind adds no Amenities, but you can trade it".to_string(),
            );
        }
        "strategic" => {
            let each = if matches!(id, "coal" | "oil" | "uranium") {
                3
            } else {
                2
            };
            say(
                "Effect",
                format!("Each one you improve adds {each} a turn to your stock, which units and some buildings and projects use up"),
            );
        }
        _ => {}
    }
    if let Some(harvest) = &spec.harvest {
        say(
            "Harvest",
            format!(
                "A Builder can turn it into {} {} at once, and more later in the game{}. The resource is then gone",
                number(harvest.amount),
                title(&harvest.yield_type),
                harvest.tech.as_ref().map_or(String::new(), |tech| {
                    format!(", once you have {}", title_in("techs", tech))
                })
            ),
        );
    }
    facts
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn no_marks_left<'a>(lines: impl Iterator<Item = &'a String>) {
        for line in lines {
            assert!(
                !line.is_empty() && !line.contains(['{', '}', '_']),
                "{line}"
            );
        }
    }

    /// Every project says what it does, and each row of the table is used.
    #[test]
    fn every_project_says_what_it_does() {
        let rules = Rules::shipped();
        let effects = rules.projects.values().flat_map(|spec| &spec.effects);
        let used: BTreeSet<&str> = effects.map(|(key, _)| key.as_str()).collect();
        let known: BTreeSet<&str> = PROJECT_WORDS.iter().map(|(key, _)| *key).collect();
        assert_eq!(used, known);
        let words = project_words(&rules);
        assert_eq!(words.len(), rules.projects.len() - 1);
        for (id, lines) in &words {
            assert!(!lines.is_empty(), "{id}");
            no_marks_left(lines.iter());
        }
        assert_eq!(
            words["theater_square_festival"][1],
            "+5 Great Artist, +5 Great Musician and +5 Great Writer points when it is done, rising to 40 each as you gain technologies and civics"
        );
        assert_eq!(words["build_nuclear_device"], ["+1 Nuclear Device"]);
        assert_eq!(
            words["carnival"][1],
            "+1 Amenity in the city while it works on this"
        );
        assert_eq!(
            words["carbon_recapture"][0],
            "Takes 50K off the CO₂ you have given off"
        );
    }

    /// Every effect of a technology or a civic has words or is a yield on an
    /// improvement, and each row of the table is used.
    #[test]
    fn every_effect_of_a_tree_has_words() {
        let rules = Rules::shipped();
        let mut used = BTreeSet::new();
        let nodes = rules.techs.iter().chain(rules.civics.iter());
        for (id, spec) in nodes {
            for (key, figure) in &spec.effects {
                let own = format!("{id}/{key}");
                let mut rows = TREE_WORDS.iter();
                let row = rows.find(|(known, _)| *known == own);
                let row = row.or_else(|| TREE_WORDS.iter().find(|(known, _)| known == key));
                match row {
                    Some((known, _)) => {
                        used.insert(*known);
                    }
                    None => {
                        let words = tree_effect_words(&rules, id, key, *figure);
                        assert_ne!(words, title(key), "{id}: {key}");
                    }
                }
            }
        }
        let known: BTreeSet<&str> = TREE_WORDS.iter().map(|(key, _)| *key).collect();
        assert_eq!(used, known);
        let words = tree_words(&rules);
        no_marks_left(words.values().flat_map(|lines| lines.values()));
        assert_eq!(words["mercantilism"]["camp_food"], "+1 Food on each Camp");
        assert_eq!(
            words["pottery"]["harvest_farm_resources"],
            "Builders can harvest Maize, Rice and Wheat: a payment at once, and the resource is gone"
        );
    }

    /// A page says where each resource lies and what it brings.
    #[test]
    fn every_resource_says_what_it_brings() {
        for (id, spec) in &Rules::shipped().resources {
            let facts = resource_facts(id, spec);
            let brings = |label: &str| matches!(label, "Effect" | "Harvest");
            assert!(facts.iter().any(|(label, _)| brings(label)), "{id}");
            no_marks_left(facts.iter().map(|(_, words)| words));
        }
    }
}
