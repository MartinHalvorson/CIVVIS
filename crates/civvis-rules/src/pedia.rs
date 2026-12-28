//! The Civilopedia, generated from whatever ruleset is loaded.
//!
//! Unciv builds its in-game encyclopedia out of the ruleset rather than
//! writing it by hand, which means a mod gets documentation for free and the
//! documentation cannot drift from the rules. Now that `--mods` exists here
//! (see [MODS.md](../docs/MODS.md)), the same argument applies: a mod author
//! who halves the Warrior's cost should see the new number, not ours.
//!
//! So this reads `Rules` and nothing else. Every entry is a name, a one-line
//! summary, a list of facts, and links to the entries it depends on.
//! `civvis pedia` prints it, `GET /pedia` serves it, and the GUI browses it.

use crate::shared_sort::SharedSort;
use serde::Serialize;
use std::collections::BTreeMap;

use crate::great_person_words::great_person_words;
use crate::leader_roster;
use crate::leaders;
use crate::name::Name;
use crate::rules::{BuildingSpec, DifficultySpec, Rules, WonderSpec, Yields, ERA_NAMES};
use crate::shown_names::shown_name;

mod effects;
mod ground;
mod land;
mod people;
mod policies;
mod promotions;
mod units;
mod unlocks;
mod wonders_of_nature;
mod work;

pub use people::{city_state_words, governor_words};
pub use work::{project_words, tree_words};

#[derive(Clone, Debug, Serialize)]
pub struct Entry {
    /// `category/id`, which is also how links are written.
    pub key: String,
    pub category: String,
    pub id: String,
    pub name: String,
    pub summary: String,
    /// Label/value pairs, in the order they should be read.
    pub facts: Vec<(String, String)>,
    /// Keys of entries this one depends on.
    pub links: Vec<String>,
}

/// Ruleset identifiers are snake_case; a reader wants words, and the name the
/// game itself prints where the id's own words are not it.
pub fn title(id: &str) -> String {
    if let Some(name) = shown_name(id) {
        return name.to_string();
    }
    id.split('_')
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// `title`, in the category it stands in: three civics share an id with a
/// government of another name.
pub fn title_in(category: &str, id: &str) -> String {
    shown_name(&format!("{category}/{id}")).map_or_else(|| title(id), str::to_string)
}

/// "a Campus", "an Aqueduct": the names here are said as they are spelled.
/// "an Archer", "a Campus": an id's name with its article.
pub fn with_article(id: &str) -> String {
    let name = title(id);
    format!("{} {name}", article(&name))
}

fn article(name: &str) -> &'static str {
    // "a University": the sound decides, not the letter.
    if name.starts_with(['A', 'E', 'I', 'O', 'U']) && !name.starts_with("Uni") {
        "an"
    } else {
        "a"
    }
}

pub(crate) fn number(value: f64) -> String {
    if (value - value.round()).abs() < 1e-9 {
        format!("{}", value.round() as i64)
    } else {
        format!("{value:.1}")
    }
}

fn yields_summary(yields: Yields) -> Option<String> {
    let parts: Vec<String> = [
        ("Food", yields.food),
        ("Production", yields.production),
        ("Gold", yields.gold),
        ("Science", yields.science),
        ("Culture", yields.culture),
        ("Faith", yields.faith),
    ]
    .into_iter()
    .filter(|(_, value)| *value != 0.0)
    .map(|(name, value)| {
        format!(
            "{}{} {name}",
            if value > 0.0 { "+" } else { "" },
            number(value)
        )
    })
    .collect();
    (!parts.is_empty()).then(|| parts.join(", "))
}

fn era_name(era: usize) -> String {
    title(ERA_NAMES.get(era).copied().unwrap_or("unknown"))
}

/// A builder that keeps each catalogue's construction to the interesting bits.
struct Builder {
    entries: Vec<Entry>,
}

impl Builder {
    fn push(
        &mut self,
        category: &str,
        id: &str,
        summary: impl Into<String>,
        facts: Vec<(String, String)>,
        links: Vec<String>,
    ) {
        self.entries.push(Entry {
            key: format!("{category}/{id}"),
            category: category.to_string(),
            id: id.to_string(),
            name: title_in(category, id),
            summary: summary.into(),
            facts,
            links,
        });
    }

    /// The entry just pushed goes by the name its own row gives it.
    fn named(&mut self, name: &str) {
        if let Some(entry) = self.entries.last_mut().filter(|_| !name.is_empty()) {
            entry.name = name.to_string();
        }
    }
}

/// The pedia category an unlock belongs to. Kinds the pedia does not write
/// pages for get no link rather than a broken one.
fn unlock_key(kind: &str, id: &str) -> Option<String> {
    let category = match kind {
        "unit" => "units",
        "building" => "buildings",
        "district" => "districts",
        "wonder" => "wonders",
        "improvement" => "improvements",
        "policy" => "policies",
        "government" => "governments",
        "resource" => "resources",
        "project" => "projects",
        _ => return None,
    };
    Some(format!("{category}/{id}"))
}

/// Facts and links shared by everything that can be gated behind the trees.
/// What a level changes: for the computer's players first, then for you.
fn difficulty_facts(spec: &DifficultySpec, levels: usize) -> Vec<(String, String)> {
    let mut facts = Vec::new();
    let mut say = |label: &str, value: String| facts.push((label.to_string(), value));
    say("Level", format!("Lv {} of {levels}", spec.order + 1));
    if let Some(yields) = yields_summary(spec.ai_yield_pct) {
        // The figures are percentages: "+100% Production", not "+100".
        say(
            "AI players' yields",
            yields.replace(' ', "% ").replace(",%", ","),
        );
    }
    if spec.ai_combat_strength != 0.0 {
        say("AI Combat Strength", signed(spec.ai_combat_strength));
    }
    if spec.ai_xp_pct != 0.0 {
        say(
            "AI experience",
            format!("{}% from combat", signed(spec.ai_xp_pct)),
        );
    }
    if !spec.ai_bonus_units.is_empty() {
        let mut listed: Vec<String> = spec
            .ai_bonus_units
            .iter()
            .map(|(unit, count)| match count {
                1 => format!("1 {}", title(unit)),
                more => format!("{more} {}s", title(unit)),
            })
            .collect();
        listed.sort();
        say(
            "AI starts with",
            format!("{} more than you", listed.join(", ")),
        );
    }
    for building in &spec.starting_buildings {
        if building.minor_only {
            say(
                "City-states",
                format!("Start with {}", title(&building.building)),
            );
        }
    }
    if spec.human_combat_strength != 0.0 {
        say("Your Combat Strength", signed(spec.human_combat_strength));
    }
    if spec.human_xp_pct != 0.0 {
        say(
            "Your experience",
            format!("{}% from combat", signed(spec.human_xp_pct)),
        );
    }
    if spec.human_camp_gold != 0.0 {
        say(
            "Barbarian Outposts",
            format!(
                "{} Gold {} to you for each one you clear",
                number(spec.human_camp_gold.abs()),
                if spec.human_camp_gold > 0.0 {
                    "more"
                } else {
                    "less"
                }
            ),
        );
    }
    if spec.ai_yield_pct.total() != 0.0 {
        say(
            "Note",
            "The AI players' yields are as measured in games of Civilization VI: \
             one level above what its files seem to say"
                .to_string(),
        );
    }
    facts
}

/// "+2" or "-1".
fn signed(value: f64) -> String {
    format!("{}{}", if value > 0.0 { "+" } else { "" }, number(value))
}

/// "Barracks or Stable".
fn any_of(ids: &[Name]) -> String {
    let names: Vec<String> = ids.iter().map(|id| title(id)).collect();
    match names.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} or {last}", rest.join(", ")),
        _ => names.concat(),
    }
}

/// The Great Person points a building or a wonder earns, and the Great Works
/// it holds.
fn people_and_works(
    points: &BTreeMap<String, f64>,
    slots: &BTreeMap<String, i32>,
) -> Vec<(String, String)> {
    let mut facts = Vec::new();
    if !points.is_empty() {
        let each: Vec<String> = points
            .iter()
            .map(|(kind, amount)| format!("+{} Great {}", number(*amount), title(kind)))
            .collect();
        facts.push(("Points a turn".to_string(), each.join(", ")));
    }
    if !slots.is_empty() {
        let each: Vec<String> = slots
            .iter()
            .map(|(kind, count)| match kind.as_str() {
                "any" => format!("{count} of any kind"),
                "religious_art" => format!("{count} religious art"),
                "relic" | "artifact" if *count != 1 => format!("{count} {kind}s"),
                _ => format!("{count} {kind}"),
            })
            .collect();
        facts.push(("Great Work slots".to_string(), each.join(", ")));
    }
    facts
}

/// Which of its gifts a building or a wonder also gives the cities near it.
fn reach_words(yields: Yields, amenity: f64, range: i32) -> Option<String> {
    if range <= 0 {
        return None;
    }
    let mut given: Vec<&str> = [
        ("Food", yields.food),
        ("Production", yields.production),
        ("Gold", yields.gold),
        ("Science", yields.science),
        ("Culture", yields.culture),
        ("Faith", yields.faith),
        ("Amenities", amenity),
    ]
    .into_iter()
    .filter(|(_, value)| *value != 0.0)
    .map(|(name, _)| name)
    .collect();
    let last = given.pop()?;
    let given = if given.is_empty() {
        last.to_string()
    } else {
        format!("{} and {last}", given.join(", "))
    };
    // The Estádio do Maracanã's range is 100,000 tiles.
    Some(if range > 1000 {
        format!("Every city of yours gets the {given}")
    } else {
        format!("Each of your cities within {range} tiles gets the {given}")
    })
}

/// Where a wonder can stand.
fn wonder_placement(spec: &WonderSpec) -> Vec<String> {
    let mut placement = Vec::new();
    // The three kinds of Floodplains are one to the reader.
    let mut ground: Vec<String> = Vec::new();
    for name in spec.terrain.iter().chain(spec.feature.iter()) {
        let shown = if name.ends_with("floodplains") {
            "Floodplains".to_string()
        } else {
            title(name)
        };
        if !ground.contains(&shown) {
            ground.push(shown);
        }
    }
    let ground = ground.join(" or ");
    match spec.placement.as_str() {
        "mountain" => placement.push("on a Mountain that is not a volcano".to_string()),
        "lake_adjacent_land" => placement.push("on a Lake tile beside land".to_string()),
        "adjacent_capital" => placement.push("beside your Capital".to_string()),
        "golden_gate_bridge" => placement
            .push("on a Coast tile with land on two opposite sides and water between".to_string()),
        "panama_canal" => placement.push(
            "on flat land where a canal can join two waters, or a city and water".to_string(),
        ),
        _ if spec.water && spec.coast => placement.push("on a Coast tile beside land".to_string()),
        _ => match (ground.is_empty(), spec.hills) {
            (true, Some(true)) => placement.push("on Hills".to_string()),
            (true, Some(false)) => placement.push("on flat land".to_string()),
            (true, None) => {}
            (false, Some(true)) => placement.push(format!("on {ground} Hills")),
            (false, Some(false)) => placement.push(format!("on flat {ground}")),
            (false, None) => placement.push(format!("on {ground}")),
        },
    }
    if spec.river {
        placement.push("beside a river".to_string());
    }
    if spec.coast && !spec.water {
        placement.push("beside the Coast".to_string());
    }
    if spec.adjacent_mountain {
        placement.push("beside a Mountain".to_string());
    }
    if let Some(district) = &spec.adjacent_district {
        let buildings = if spec.requires_any_buildings.is_empty() {
            &spec.requires_buildings
        } else {
            &spec.requires_any_buildings
        };
        placement.push(if buildings.is_empty() {
            format!("beside {}", with_article(district))
        } else {
            format!(
                "beside {} with {} {}",
                with_article(district),
                article(&title(&buildings[0])),
                any_of(buildings)
            )
        });
    }
    if let Some(resource) = &spec.adjacent_resource {
        placement.push(format!("beside {}", title(resource)));
    }
    if let Some(improvement) = &spec.adjacent_improvement {
        placement.push(format!("beside {}", with_article(improvement)));
    }
    placement
}

fn gates(tech: &Option<Name>, civic: &Option<Name>) -> (Vec<(String, String)>, Vec<String>) {
    let mut facts = Vec::new();
    let mut links = Vec::new();
    if let Some(tech) = tech {
        facts.push(("Unlocked by".to_string(), title(tech)));
        links.push(format!("techs/{tech}"));
    }
    if let Some(civic) = civic {
        facts.push(("Unlocked by".to_string(), title_in("civics", civic)));
        links.push(format!("civics/{civic}"));
    }
    (facts, links)
}

/// What a building does beyond its yields and slots, a line for each thing.
fn building_effects(id: &str, spec: &BuildingSpec) -> Vec<String> {
    let mut lines = Vec::new();
    // `GOVERNMENT_PLAZA` buildings: a title each (`Game::complete_building`).
    if spec.government_tier > 0 {
        lines.push("+1 Governor Title".to_string());
    }
    if spec.trade_route_capacity != 0 {
        // A Market and a Lighthouse in one city are worth one route.
        let family = spec.replaces.as_deref().unwrap_or(id);
        let other = match family {
            "market" => " unless this city has one from its Lighthouse",
            "lighthouse" => " unless this city has one from its Market",
            _ => "",
        };
        lines.push(format!(
            "You can run {} more Trade Route{other}",
            spec.trade_route_capacity
        ));
    }
    lines.extend(effects::effect_words(&spec.effects, spec.regional_range));
    lines
}

/// The same of a world wonder.
fn wonder_effects(spec: &WonderSpec) -> Vec<String> {
    let mut lines = effects::effect_words(&spec.effects, spec.regional_range);
    if spec
        .contextual_modifiers
        .iter()
        .any(|id| id == "mont_st_michel_grant_martyr")
    {
        lines.push(
            "Each of your Apostles is a Martyr as well as the promotion you choose".to_string(),
        );
    }
    if spec.regional_loyalty != 0.0 {
        lines.push(format!(
            "+{} Loyalty a turn in each of your cities within {} tiles",
            number(spec.regional_loyalty),
            spec.regional_range
        ));
    }
    lines
}

fn effect_facts(lines: Vec<String>) -> impl Iterator<Item = (String, String)> {
    lines.into_iter().map(|line| ("Effect".to_string(), line))
}

/// Everything the loaded ruleset can tell a reader, sorted by category then
/// name so the order is stable across runs and across mods.
pub fn entries(rules: &Rules) -> Vec<Entry> {
    let mut b = Builder {
        entries: Vec::new(),
    };

    for (id, spec) in &rules.units {
        let (mut facts, mut links) = gates(&spec.tech, &spec.civic);
        facts.insert(0, units::cost_fact(id, spec));
        facts.extend(units::unit_facts(rules, id, spec));
        links.extend(
            (spec.requires_resource.iter()).map(|resource| format!("resources/{resource}")),
        );
        links.extend((spec.requires_building.iter()).map(|id| format!("buildings/{id}")));
        links.extend((spec.requires_district.iter()).map(|id| format!("districts/{id}")));
        let built = spec.builds.iter().filter(|id| {
            let row = rules.improvements.get(**id);
            row.is_some_and(|row| row.is_in_play(id))
        });
        links.extend(built.map(|id| format!("improvements/{id}")));
        links.extend((spec.upgrade_to.iter()).map(|id| format!("units/{id}")));
        if id == "nihang" {
            links.extend(people::city_state_link(rules, "Lahore"));
        }
        if let Some(civ) = &spec.unique_to {
            facts.push(("Unique to".to_string(), units::owner_words(id, civ)));
            // Content can name a civilization the ruleset has not defined yet
            // — validate reports those. Say who owns it, but do not offer a
            // link to a page that does not exist.
            if rules.civs.contains_key(civ) {
                links.push(format!("civs/{civ}"));
            }
        }
        if let Some(replaced) = &spec.replaces {
            facts.push(("Replaces".to_string(), title(replaced)));
            links.push(format!("units/{replaced}"));
        }
        let summary = match (spec.unique_to.as_ref(), spec.strength > 0.0) {
            (Some(civ), _) => format!("{} unique {} unit", civ, title(&spec.promotion_class)),
            (None, true) => format!("{} unit", title(&spec.promotion_class)),
            (None, false) => format!("{} unit", title(&spec.class)),
        };
        b.push("units", id, summary, facts, links);
    }

    for (id, spec) in &rules.buildings {
        let (mut facts, mut links) = gates(&spec.tech, &spec.civic);
        // The Palace comes with the Capital: its row's cost is never paid.
        if spec.buildable || spec.cost > 1.0 {
            facts.insert(
                0,
                (
                    "Cost".to_string(),
                    format!("{} Production", number(spec.cost)),
                ),
            );
        }
        if let Some(district) = &spec.district {
            facts.push(("District".to_string(), title(district)));
            links.push(format!("districts/{district}"));
        }
        if let Some(yields) = yields_summary(spec.yields) {
            facts.push(("Yields".to_string(), yields));
        }
        for (label, value) in [("Housing", spec.housing), ("Amenities", spec.amenity)] {
            if value != 0.0 {
                facts.push((label.to_string(), signed(value)));
            }
        }
        if spec.maintenance != 0.0 {
            facts.push((
                "Maintenance".to_string(),
                format!("{} Gold", number(spec.maintenance)),
            ));
        }
        if spec.power != 0.0 {
            facts.push(("Power needed".to_string(), number(spec.power)));
        }
        if spec.outer_defense != 0 {
            facts.push((
                "Wall strength".to_string(),
                format!("+{}", spec.outer_defense),
            ));
        }
        facts.extend(people_and_works(
            &spec.great_person_points,
            &spec.great_work_slots,
        ));
        if spec.citizen_slots != 0 {
            facts.push((
                "Specialist slots".to_string(),
                spec.citizen_slots.to_string(),
            ));
        }
        for required in &spec.requires {
            facts.push(("Requires".to_string(), title(required)));
        }
        // Any one of these will do: an Armory stands on a Barracks or a Stable,
        // and no city can have both.
        if !spec.requires_any.is_empty() {
            facts.push(("Requires".to_string(), any_of(&spec.requires_any)));
        }
        for required in spec.requires.iter().chain(spec.requires_any.iter()) {
            links.push(format!("buildings/{required}"));
        }
        if spec.government_tier > 0 {
            facts.push((
                "Requires".to_string(),
                format!("A tier {} government, now or before", spec.government_tier),
            ));
        }
        if let Some(belief) = &spec.worship_belief {
            facts.push((
                "Requires".to_string(),
                format!("The {} belief in the city's religion", title(belief)),
            ));
            if rules.beliefs.worship.contains_key(belief) {
                links.push(format!("beliefs/{belief}"));
            }
        }
        for line in effects::requirement_words(&spec.effects) {
            facts.push(("Requires".to_string(), line));
        }
        if !spec.excludes.is_empty() {
            facts.push(("Never with".to_string(), any_of(&spec.excludes)));
        }
        if let Some(replaced) = &spec.replaces {
            facts.push(("Replaces".to_string(), title(replaced)));
            links.push(format!("buildings/{replaced}"));
        }
        if let Some(civ) = &spec.unique_to {
            facts.push(("Unique to".to_string(), civ.clone()));
            // Content can name a civilization the ruleset has not defined yet
            // — validate reports those. Say who owns it, but do not offer a
            // link to a page that does not exist.
            if rules.civs.contains_key(civ) {
                links.push(format!("civs/{civ}"));
            }
        }
        facts.extend(effect_facts(building_effects(id, spec)));
        if let Some(reach) = reach_words(spec.yields, spec.amenity, spec.regional_range) {
            facts.push((
                "Reach".to_string(),
                format!("{reach}. A second one near a city adds nothing"),
            ));
        }
        b.push("buildings", id, "Building", facts, links);
    }

    for (id, spec) in &rules.districts {
        let (mut facts, mut links) = gates(&spec.tech, &spec.civic);
        // Only a Spaceport keeps its price (`Game::district_cost_for_placement`).
        let cost = match (spec.buildable, id == "spaceport") {
            (false, _) => "None: it comes with the city".to_string(),
            (_, true) => format!("{} Production", number(spec.cost)),
            _ => format!(
                "{} Production, and more with each technology and civic you have",
                number(spec.cost)
            ),
        };
        facts.insert(0, ("Cost".to_string(), cost));
        facts.extend(land::district_facts(rules, id, spec));
        if let Some(base) = spec
            .replaces
            .filter(|base| rules.districts.contains_key(base.as_str()))
        {
            links.push(format!("districts/{base}"));
        }
        if let Some(civ) = &spec.unique_to {
            facts.push(("Unique to".to_string(), civ.clone()));
            // Content can name a civilization the ruleset has not defined yet
            // — validate reports those. Say who owns it, but do not offer a
            // link to a page that does not exist.
            if rules.civs.contains_key(civ) {
                links.push(format!("civs/{civ}"));
            }
        }
        // A civilization's own district runs the projects of the one it replaces.
        let family = spec.replaces.as_ref().unwrap_or(id);
        links.extend(work::projects_of(rules, family));
        let summary = if spec.specialty {
            "Specialty district"
        } else {
            "District"
        };
        b.push("districts", id, summary, facts, links);
    }

    for (id, spec) in &rules.wonders {
        let (mut facts, links) = gates(&spec.tech, &spec.civic);
        facts.insert(
            0,
            (
                "Cost".to_string(),
                format!("{} Production", number(spec.cost)),
            ),
        );
        if let Some(yields) = yields_summary(spec.yields) {
            facts.push(("Yields".to_string(), yields));
        }
        for (label, value) in [("Housing", spec.housing), ("Amenities", spec.amenity)] {
            if value != 0.0 {
                facts.push((label.to_string(), number(value)));
            }
        }
        facts.extend(people_and_works(
            &spec.great_person_points,
            &spec.great_work_slots,
        ));
        let placement = wonder_placement(spec);
        if !placement.is_empty() {
            facts.push(("Placement".to_string(), placement.join(", ")));
        }
        if spec.founded_religion {
            facts.push(("Requires".to_string(), "A religion you founded".to_string()));
        }
        facts.extend(effect_facts(wonder_effects(spec)));
        if let Some(reach) = reach_words(spec.yields, spec.amenity, spec.regional_range) {
            facts.push(("Reach".to_string(), reach));
        }
        b.push(
            "wonders",
            id,
            "World wonder — only one may exist",
            facts,
            links,
        );
    }

    for (tree, catalogue) in [("techs", &rules.techs), ("civics", &rules.civics)] {
        for (id, spec) in catalogue {
            let mut facts = vec![
                (
                    "Cost".to_string(),
                    format!(
                        "{} {}",
                        number(spec.cost),
                        if tree == "techs" {
                            "Science"
                        } else {
                            "Culture"
                        }
                    ),
                ),
                ("Era".to_string(), era_name(spec.era)),
            ];
            let mut links = Vec::new();
            if !spec.requires.is_empty() {
                facts.push((
                    "Requires".to_string(),
                    spec.requires
                        .iter()
                        .map(|r| title_in(tree, r))
                        .collect::<Vec<_>>()
                        .join(", "),
                ));
                links.extend(spec.requires.iter().map(|r| format!("{tree}/{r}")));
            }
            if let Some(boost) = &spec.boost {
                facts.push((
                    if tree == "techs" {
                        "Eureka"
                    } else {
                        "Inspiration"
                    }
                    .to_string(),
                    format!("{} × {}", title(&boost.trigger), boost.count),
                ));
            }
            facts.extend(unlocks::facts(rules, spec));
            links.extend(
                spec.unlocks
                    .iter()
                    .filter_map(|unlock| unlock_key(&unlock.kind, &unlock.id)),
            );
            facts.extend(work::tree_facts(rules, id, spec));
            let summary = if tree == "techs" {
                format!("{} technology", era_name(spec.era))
            } else {
                format!("{} civic", era_name(spec.era))
            };
            b.push(tree, id, summary, facts, links);
        }
    }

    for (id, spec) in &rules.civs {
        // A civilization of ours is only a name and a leader in a game, and
        // most of them setup no longer offers: those have no page.
        if let Some(ours) = leader_roster::outside_civ6(id) {
            if ours.available {
                let summary = format!(
                    "Not in Civilization VI. Led by {}, with no special abilities, units or agenda",
                    ours.leader
                );
                let facts = vec![(
                    "To play it".to_string(),
                    format!("Choose {} when you set up a game", ours.pool.name()),
                )];
                b.push("civs", id, summary, facts, Vec::new());
            }
            continue;
        }
        // One line an ability: its name, and what it does. The leader is in the
        // summary, which is what the reader's search looks in. A mod's note may
        // be a sentence instead.
        let abilities: Option<Vec<_>> = (spec.note.lines())
            .map(|line| line.split_once(": "))
            .map(|line| line.map(|(name, does)| (name.to_string(), does.to_string())))
            .collect();
        let (summary, mut facts) = match abilities {
            Some(lines) if lines.len() > 1 => (format!("Led by {}", spec.leader), lines),
            _ => (
                spec.note.clone(),
                vec![("Leader".to_string(), spec.leader.clone())],
            ),
        };
        // The others who may lead it, each with what he or she does instead.
        for leader in leaders::others(Some(id.as_str())) {
            facts.push((format!("Under {}", leader.name), leader.note.to_string()));
        }
        let mut links = Vec::new();
        if let Some(agenda) = &spec.agenda {
            let name = rules
                .agendas
                .get(agenda)
                .map(|spec| spec.name.clone())
                .unwrap_or_else(|| title(agenda));
            facts.push(("Agenda".to_string(), name));
            links.push(format!("agendas/{agenda}"));
        }
        for unit in rules
            .units
            .iter()
            .filter(|(name, unit)| {
                (unit.unique_to.as_deref() == Some(id.as_str())
                    || spec.unique_unit.as_deref() == Some(name.as_str()))
                    && units::trained_here(name)
            })
            .map(|(name, _)| name)
        {
            facts.push(("Unique unit".to_string(), title(unit)));
            links.push(format!("units/{unit}"));
        }
        for district in rules
            .districts
            .iter()
            .filter(|(_, d)| d.unique_to.as_deref() == Some(id.as_str()))
            .map(|(name, _)| name)
        {
            facts.push(("Unique district".to_string(), title(district)));
            links.push(format!("districts/{district}"));
        }
        for building in rules
            .buildings
            .iter()
            .filter(|(_, spec)| spec.unique_to.as_deref() == Some(id.as_str()))
            .map(|(name, _)| name)
        {
            facts.push(("Unique building".to_string(), title(building)));
            links.push(format!("buildings/{building}"));
        }
        for improvement in rules
            .improvements
            .iter()
            .filter(|(_, spec)| spec.unique_to.as_deref() == Some(id.as_str()))
            .map(|(name, _)| name)
        {
            facts.push(("Unique improvement".to_string(), title(improvement)));
            links.push(format!("improvements/{improvement}"));
        }
        for (governor, spec) in &rules.governors {
            if spec.unique_to.as_deref() == Some(id.as_str()) {
                facts.push(("Unique Governor".to_string(), spec.name.clone()));
                links.push(format!("governors/{governor}"));
            }
        }
        b.push("civs", id, summary, facts, links);
    }

    for (id, spec) in &rules.agendas {
        let whose = rules.civs.iter().find(|(civ, row)| {
            row.agenda.as_deref() == Some(id.as_str()) && leader_roster::outside_civ6(civ).is_none()
        });
        let Some((civ, row)) = whose else {
            continue; // No leader anyone can meet has it.
        };
        let elsewhere = match spec.in_civ6.as_str() {
            "" => "The same",
            other => other,
        };
        b.push(
            "agendas",
            id,
            format!("What {} ({civ}) thinks of other civilizations", row.leader),
            vec![
                ("In CIVVIS".to_string(), spec.description.clone()),
                ("In Civilization VI".to_string(), elsewhere.to_string()),
            ],
            vec![format!("civs/{civ}")],
        );
        b.named(&spec.name);
    }

    for (id, spec) in &rules.promotions {
        let (facts, links) = promotions::facts(rules, spec);
        b.push("promotions", id, spec.note.clone(), facts, links);
    }

    for (id, spec) in &rules.policies {
        let (mut facts, mut links) = gates(&None, &spec.civic);
        facts.insert(0, ("Slot".to_string(), title(&spec.slot)));
        policies::terms(spec, &mut facts, &mut links);
        for replaced in &spec.replaces {
            facts.push(("Replaces".to_string(), title(replaced)));
            links.push(format!("policies/{replaced}"));
        }
        policies::successors(rules, *id, &mut facts, &mut links);
        b.push("policies", id, spec.note.clone(), facts, links);
    }

    for (id, spec) in &rules.governments {
        let (mut facts, links) = gates(&None, &spec.civic);
        if let Some(tier) = crate::rules::government_tier(id) {
            facts.push(("Tier".to_string(), format!("{tier} of 4")));
        }
        let slots = serde_json::to_value(spec.slots).unwrap_or_default();
        if let Some(map) = slots.as_object() {
            let mut listed: Vec<String> = map
                .iter()
                .filter(|(_, value)| value.as_i64().unwrap_or(0) > 0)
                .map(|(kind, value)| format!("{} {}", value, title(kind)))
                .collect();
            listed.sort();
            if !listed.is_empty() {
                facts.push(("Policy slots".to_string(), listed.join(", ")));
            }
        }
        facts.push((
            "Influence".to_string(),
            format!(
                "+{} a turn, and {} for every {}",
                number(spec.influence_per_turn),
                match spec.envoys_per_threshold {
                    1 => "1 Envoy".to_string(),
                    more => format!("{more} Envoys"),
                },
                number(spec.influence_threshold)
            ),
        ));
        if spec.diplomatic_favor_per_turn != 0.0 {
            facts.push((
                "Diplomatic Favor".to_string(),
                format!("+{} a turn", number(spec.diplomatic_favor_per_turn)),
            ));
        }
        b.push("governments", id, spec.note.clone(), facts, links);
    }

    for (id, spec) in &rules.improvements {
        if !spec.is_in_play(id) {
            continue;
        }
        let (mut facts, mut links) = gates(&spec.tech, &spec.civic);
        if let Some(yields) = yields_summary(spec.yields) {
            facts.insert(0, ("Yields".to_string(), yields));
        }
        facts.extend(land::improvement_facts(rules, id, spec));
        if !spec.resources.is_empty() {
            facts.push((
                "Resources".to_string(),
                spec.resources
                    .iter()
                    .map(|r| title(r))
                    .collect::<Vec<_>>()
                    .join(", "),
            ));
            links.extend(spec.resources.iter().map(|r| format!("resources/{r}")));
        }
        if let Some(owner) = &spec.unique_to {
            // A civilization's own, or its Suzerain's where a city-state gives it.
            if rules.civs.contains_key(owner) {
                facts.push(("Unique to".to_string(), owner.clone()));
                links.push(format!("civs/{owner}"));
            } else {
                facts.push(("Unique to".to_string(), format!("The Suzerain of {owner}")));
                links.extend(people::city_state_link(rules, owner));
            }
        }
        b.push("improvements", id, "Tile improvement", facts, links);
    }

    for (id, spec) in &rules.resources {
        let (mut facts, mut links) = gates(&spec.tech, &spec.civic);
        // It lies there from the start, and nobody sees it before.
        for (label, _) in &mut facts {
            *label = "Revealed by".to_string();
        }
        if let Some(yields) = yields_summary(spec.yields) {
            facts.push(("Yields".to_string(), yields));
        }
        if !spec.improvement.is_empty() {
            // On land the one, at sea another.
            let at_sea = rules.improvements.iter().find(|(name, row)| {
                row.water && **name != spec.improvement && row.resources.contains(id)
            });
            let mut improved = title(&spec.improvement);
            links.push(format!("improvements/{}", spec.improvement));
            if let Some((other, _)) = at_sea {
                improved.push_str(&format!(", or {} at sea", title(other)));
                links.push(format!("improvements/{other}"));
            }
            facts.push(("Improved by".to_string(), improved));
        }
        facts.extend(work::resource_facts(id, spec));
        b.push(
            "resources",
            id,
            format!("{} resource", title(&spec.class)),
            facts,
            links,
        );
    }

    ground::terrains(rules, &mut b);
    ground::features(rules, &mut b);

    for (id, spec) in &rules.great_people {
        b.push(
            "great_people",
            id,
            format!(
                "Great {} of the {} era. {}.",
                title(&spec.kind),
                era_name(spec.era),
                great_person_words(spec).join(". ")
            ),
            vec![
                ("Class".to_string(), format!("Great {}", title(&spec.kind))),
                ("Era".to_string(), era_name(spec.era)),
                ("Cost".to_string(), format!("{} points", number(spec.cost))),
                ("Charges".to_string(), spec.charges.to_string()),
            ],
            Vec::new(),
        );
        b.named(&spec.name);
    }

    for (id, spec) in &rules.difficulties {
        let facts = difficulty_facts(spec, rules.difficulties.len());
        b.push("difficulties", id, "Difficulty level", facts, Vec::new());
    }

    for (id, spec) in &rules.speeds {
        b.push(
            "speeds",
            id,
            "Game speed",
            vec![
                (
                    "Costs".to_string(),
                    format!("{}% of those at Standard speed", number(spec.cost_pct)),
                ),
                ("Length".to_string(), format!("{} turns", spec.turns)),
            ],
            Vec::new(),
        );
    }

    people::beliefs(rules, &mut b);
    people::city_states(rules, &mut b);
    people::governors(rules, &mut b);
    work::projects(rules, &mut b);

    b.entries.sort_by_shared(|left, right| {
        (&left.category, &left.name).cmp(&(&right.category, &right.name))
    });
    b.entries
}

/// Entries whose name, id, category or summary contains `query`, case
/// insensitively. An empty query returns everything.
pub fn search(rules: &Rules, query: &str) -> Vec<Entry> {
    let needle = query.trim().to_ascii_lowercase();
    entries(rules)
        .into_iter()
        .filter(|entry| {
            needle.is_empty()
                || entry.name.to_ascii_lowercase().contains(&needle)
                || entry.id.contains(&needle)
                || entry.category.contains(&needle)
                || entry.summary.to_ascii_lowercase().contains(&needle)
        })
        .collect()
}

/// What each building, district and wonder does beyond the yields and slots the
/// page reads from the ruleset itself, a line for each thing. The city screen's
/// list of what to build prints these: without them Kotoku-in was a name and a
/// price.
pub fn build_words(rules: &Rules) -> BTreeMap<String, Vec<String>> {
    let buildings = rules.buildings.iter().map(|(id, spec)| {
        let walls =
            (spec.outer_defense != 0).then(|| format!("+{} wall strength", spec.outer_defense));
        let lines = walls.into_iter().chain(building_effects(id, spec));
        (id.to_string(), lines.collect::<Vec<_>>())
    });
    let wonders = rules
        .wonders
        .iter()
        .map(|(id, spec)| (id.to_string(), wonder_effects(spec)));
    let districts = rules.districts.iter().map(|(id, spec)| {
        let lines = land::district_facts(rules, id, spec).into_iter();
        let lines = lines.filter_map(|(label, value)| match label.as_str() {
            "Effect" => Some(value),
            // A plain number is a yield the page has already.
            "Housing" if value.parse::<f64>().is_err() => Some(format!("Housing: {value}")),
            _ => None,
        });
        (id.to_string(), lines.collect())
    });
    let mut words: BTreeMap<_, _> = buildings.chain(wonders).chain(districts).collect();
    for lines in words.values_mut() {
        // What a concert pays there is for the day a Rock Band is at the gate.
        lines.retain(|line| !line.starts_with("A Rock Band's concert"));
    }
    words.retain(|_, lines| !lines.is_empty());
    words
}

/// Render entries for a terminal.
pub fn render(entries: &[Entry]) -> String {
    let mut out = String::new();
    let mut category = String::new();
    for entry in entries {
        if entry.category != category {
            category = entry.category.clone();
            out.push_str(&format!("\n{}\n", title(&category).to_uppercase()));
        }
        out.push_str(&format!("  {} — {}\n", entry.name, entry.summary));
        for (label, value) in &entry.facts {
            out.push_str(&format!("      {label}: {value}\n"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{entries, search, title};
    use crate::leaders;
    use crate::rules::Rules;

    /// A wonder is never offered as a bare name and price: it has words of its
    /// own, or yields or slots the page prints from the ruleset.
    #[test]
    fn everything_a_city_builds_says_what_it_does() {
        let rules = Rules::shipped();
        let words = super::build_words(&rules);
        assert_eq!(
            words["kotoku_in"],
            ["4 free Warrior Monks", "+20% Faith in this city"]
        );
        assert_eq!(words["walls"][0], "+100 wall strength");
        assert!(words["neighborhood"][0].starts_with("Housing: By the tile's Appeal"));
        assert!(!words.contains_key("library"), "+2 Science says it all");
        for (id, spec) in &rules.wonders {
            assert!(
                words.contains_key(id.as_str())
                    || !spec.great_work_slots.is_empty()
                    || spec.yields != Default::default(),
                "{id} does not say what it does"
            );
        }
    }

    #[test]
    fn the_pedia_covers_the_ruleset_and_reads_its_numbers_from_it() {
        let rules = Rules::shipped();
        let all = entries(&rules);
        // Every catalogue that has entries is represented.
        for category in [
            "units",
            "buildings",
            "districts",
            "wonders",
            "techs",
            "civics",
            "civs",
        ] {
            assert!(
                all.iter().any(|entry| entry.category == category),
                "{category} is missing from the pedia"
            );
        }
        assert_eq!(
            all.iter().filter(|entry| entry.category == "units").count(),
            rules.units.len()
        );
        let warrior = all
            .iter()
            .find(|entry| entry.key == "units/warrior")
            .expect("the Warrior is documented");
        assert_eq!(warrior.name, "Warrior");
        let cost = format!("{} Production", rules.units["warrior"].cost.round() as i64);
        assert!(warrior
            .facts
            .iter()
            .any(|(label, value)| label == "Cost" && *value == cost));
        // Links point at entries that exist.
        let keys: std::collections::BTreeSet<&str> =
            all.iter().map(|entry| entry.key.as_str()).collect();
        for entry in &all {
            for link in &entry.links {
                assert!(
                    keys.contains(link.as_str()),
                    "{} links to missing {link}",
                    entry.key
                );
            }
        }
    }

    /// The pedia describes the ruleset in play, not the one we shipped —
    /// which is the whole reason to generate it.
    #[test]
    fn the_pedia_follows_a_mod() {
        let mut rules = Rules::shared();
        Rules::edit(&mut rules)
            .units
            .get_mut("warrior")
            .unwrap()
            .cost = 7.0;
        let warrior = entries(&rules)
            .into_iter()
            .find(|entry| entry.key == "units/warrior")
            .unwrap();
        assert!(warrior
            .facts
            .iter()
            .any(|(label, value)| label == "Cost" && value == "7 Production"));
    }

    #[test]
    fn search_matches_names_categories_and_summaries() {
        let rules = Rules::shipped();
        let hits = search(&rules, "warrior");
        assert!(hits.iter().any(|entry| entry.key == "units/warrior"));
        assert!(hits.iter().all(|entry| {
            entry.name.to_ascii_lowercase().contains("warrior")
                || entry.id.contains("warrior")
                || entry.summary.to_ascii_lowercase().contains("warrior")
        }));
        assert!(search(&rules, "").len() > 500);
        assert!(search(&rules, "no such thing at all").is_empty());
    }

    #[test]
    fn a_name_the_game_prints_beats_the_id() {
        let rules = Rules::shipped();
        let entries = entries(&rules);
        let entry = |key: &str| entries.iter().find(|entry| entry.key == key).unwrap();
        let fact = |key: &str, label: &str| {
            let facts = &entry(key).facts;
            facts
                .iter()
                .find(|(name, _)| name == label)
                .unwrap()
                .1
                .clone()
        };
        assert_eq!(
            entry("civics/digital_democracy").name,
            "Distributed Sovereignty"
        );
        assert_eq!(
            entry("governments/digital_democracy").name,
            "Digital Democracy"
        );
        assert_eq!(entry("policies/gov_autocracy").name, "Autocratic Legacy");
        // A Legacy card is earned by a building, not by leaving the government.
        assert_eq!(
            fact("policies/gov_monarchy", "Unlocked by"),
            "Finishing a Government Plaza building that asks for a tier 2 \
             government, with Monarchy your latest of that tier"
        );
        assert_eq!(fact("policies/gov_monarchy", "Never under"), "Monarchy");
        assert_eq!(fact("governments/monarchy", "Tier"), "2 of 4");
        assert_eq!(fact("policies/new_deal", "Only under"), "Democracy");
        assert_eq!(
            fact("policies/medina_quarter", "Replaced by"),
            "New Deal, once you have Suffrage"
        );
        assert_eq!(
            fact("policies/strategos", "Offered"),
            "While a Great General is still to be earned"
        );
        assert_eq!(
            entry("great_people/edgar_allen_poe").name,
            "Edgar Allan Poe"
        );
        assert_eq!(entry("agendas/ally_of_enkidu").name, "Ally of Enkidu");
        // What only Faith buys is priced in Faith.
        assert_eq!(
            fact("units/apostle", "Cost"),
            "400 Faith, and 30 more for each one you have had"
        );
        assert_eq!(fact("units/warrior", "Cost"), "40 Production");
        // Any one of the promotions before it opens a promotion.
        assert_eq!(
            fact("promotions/convoy", "Requires"),
            "Rutter or Reinforced Hull"
        );
        assert_eq!(fact("promotions/convoy", "Tier"), "3 of 4");
        assert_eq!(
            fact("promotions/ranger", "Units"),
            "Scout, Skirmisher, Ranger, Spec Ops, and the unique units of this class"
        );
        assert_eq!(fact("promotions/linguist", "Units"), "Spy");
        // Either building will do, and no city can have both.
        assert_eq!(fact("buildings/armory", "Requires"), "Barracks or Stable");
        assert_eq!(fact("buildings/alchemical_society", "Requires"), "Library");
        // Every wonder but these says what it does; the two only hold Great Works.
        for wonder in entries.iter().filter(|entry| entry.category == "wonders") {
            assert!(
                ["hermitage", "sydney_opera_house"].contains(&wonder.id.as_str())
                    || wonder
                        .facts
                        .iter()
                        .any(|(label, _)| label == "Effect" || label == "Reach"),
                "{} does not say what it does",
                wonder.name
            );
        }
        assert_eq!(
            fact("wonders/petra", "Effect"),
            "+2 Food, +1 Production, +2 Gold on each Desert tile in this city, Floodplains aside"
        );
        assert_eq!(fact("wonders/petra", "Placement"), "on flat Desert");
        assert_eq!(
            fact("wonders/colossus", "Placement"),
            "on a Coast tile beside land, beside a Harbor"
        );
        // No unit walks into Uluru, whatever its row's cost.
        assert_eq!(fact("features/uluru", "Movement"), "Units cannot enter");
        assert_eq!(fact("features/marsh", "Movement"), "+1 to enter");
        // A civilization's page has its own ability and its leader's, each under
        // its name. Until 2026-12-25 half of them told of one, or of leaders
        // nobody can play here.
        for (civ, spec) in &rules.civs {
            if crate::leader_roster::outside_civ6(civ).is_some() {
                continue;
            }
            let page = entry(&format!("civs/{civ}"));
            assert_eq!(page.summary, format!("Led by {}", spec.leader));
            assert_eq!(spec.note.lines().count(), 2, "{civ}");
            for ((name, does), line) in page.facts.iter().zip(spec.note.lines()) {
                assert_eq!(line, format!("{name}: {does}"), "{civ}");
                assert!(does.ends_with('.') && does.len() < 480, "{civ}: {does}");
            }
            let others = page
                .facts
                .iter()
                .filter(|fact| fact.0.starts_with("Under "));
            assert_eq!(
                others.count(),
                leaders::others(Some(civ.as_str())).count(),
                "{civ}"
            );
        }
        // An agenda's page is its leader's, and what it says of this game is
        // its measure's one sentence: until 2026-12-25 each had a story of its
        // own, and over twenty had a name Civilization VI does not know.
        let mut said = std::collections::BTreeMap::new();
        for agenda in entries.iter().filter(|entry| entry.category == "agendas") {
            let spec = &rules.agendas[agenda.id.as_str()];
            let words = said
                .entry((&spec.measure, &spec.approves_of))
                .or_insert(&spec.description);
            assert_eq!(*words, &spec.description, "{}", agenda.name);
            assert!(agenda.links[0].starts_with("civs/"), "{}", agenda.name);
        }
        assert_eq!(said.len(), 12);
        assert_eq!(
            entry("agendas/citadel_of_civilisation").name,
            "Perpetually on Guard"
        );
        // Ours are said to be ours, and those setup does not offer have no page.
        let ours = |civ: &str| {
            entries
                .iter()
                .find(|entry| entry.key == format!("civs/{civ}"))
        };
        assert!(ours("Argentina").is_some_and(|page| {
            page.summary.starts_with("Not in Civilization VI.") && page.links.is_empty()
        }));
        assert!(ours("Serbia").is_none());
        assert!(!entries.iter().any(|entry| entry.key == "agendas/liberator"));
        // A civilization's page names every unit only it can train.
        assert!(entry("civs/Arabia")
            .links
            .contains(&"units/mamluk".to_string()));
        for unused in ["improvements/supply_drop", "improvements/rock_concert"] {
            assert!(!entries.iter().any(|entry| entry.key == unused), "{unused}");
        }
        let cold_war = &entry("civics/cold_war").facts;
        assert!(!format!("{cold_war:?}").contains("Rock Concert"));
        assert!(!entries
            .iter()
            .flat_map(|entry| &entry.facts)
            .any(|(_, value)| ["a A", "a E", "a I", "a O", "a U"]
                .iter()
                .any(|slip| value.contains(&format!("beside {slip}")))));
        // Every name in the table belongs to something the rules hold.
        assert!(crate::shown_names::SHOWN_NAMES.len() > 130);
    }

    #[test]
    fn titles_are_readable() {
        assert_eq!(title("giant_death_robot"), "Giant Death Robot");
        assert_eq!(title("warrior"), "Warrior");
    }
}
