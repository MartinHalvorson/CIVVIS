//! What a unit can do beside its numbers, in words.
//!
//! As in `effects.rs`, a figure the rules hold is read from the rules in play.
//! What only the engine knows of a unit (`src/game/unit_abilities.rs` and its
//! neighbors) is a sentence here, and that module's tests hold the two to the
//! same figures.

use super::effects::fill;
use super::{number, signed, title, title_in};
use crate::rules::{Rules, UnitSpec};

type Facts = Vec<(String, String)>;

/// The effects a unit's row can carry. The marks are those of
/// `effects::WORDS`; `id/key` is for one unit alone, and an empty sentence is a
/// figure another sentence gives.
const WORDS: &[(&str, &str)] = &[
    ("adjacent_combat_strength", "+{} Combat Strength or Religious Strength for your other units beside it"),
    ("adjacent_religious_strength", ""),
    ("home_religious_strength", "+{} Religious Strength in your own land"),
    ("defend_ranged", "+{} Combat Strength against ranged attacks"),
    ("see_through_woods", "Sees through Woods and Rainforest"),
    ("woods_move_cost", "Woods and Rainforest do not slow it"),
    ("hills_move_cost", "Hills do not slow it"),
    ("ignore_terrain_cost", "No ground slows it"),
    ("ignore_shores", "Going to sea and landing cost it no extra Movement"),
    ("ignore_rivers", "Crossing a river costs it no extra Movement"),
    ("jong/escort_mobility", "A unit that sails with it goes as far as it does"),
    ("escort_mobility", "A civilian or support unit that moves with it goes as far as it does"),
    ("force_retreat",
     "Pushes back a defender that survives its attack. One with nowhere to go takes more damage"),
    ("no_wounded_penalty", "Fights at full strength however badly it is hurt"),
    ("support_multiplier",
     "{} times the usual Support bonus, the strength a defender gets from your units beside it"),
    ("flanking_multiplier",
     "{} times the usual Flanking bonus, the strength an attacker gets from your units beside its target"),
    ("gold_on_kill_strength_pct", "Each kill pays Gold equal to {}% of the loser's Combat Strength"),
    ("culture_on_home_continent_kill_strength_pct",
     "Each kill on your Capital's continent pays Culture equal to {}% of the loser's Combat Strength"),
    ("kill_general_points", "Each kill earns {} Great General points"),
    ("pillage_cost", "Pillages for 1 Movement, where others pay 3"),
    ("heal_after_action", "Heals every turn, even one it moved or attacked in"),
    ("attack_after_move", "Can attack on a turn it has moved, as other siege units cannot"),
    ("extra_attacks", "Can attack {} more time each turn"),
    ("move_after_attack", "Can move after it attacks, with the Movement it has left"),
    ("advanced_coastal_raid", "Can raid the coast from the water, pillaging land beside it, at no cost in Movement"),
    ("needs_two_citizens", "Only a city with 2 or more Population can train it"),
    ("adjacent_heal", "Your fighting units beside it heal {} more a turn"),
    ("adjacent_movement", "+{} Movement for your units that start their turn beside it"),
    ("adjacent_siege_range", "+{} Range for your siege units beside it"),
    ("adjacent_siege_bombard", "+{} Bombard Strength for your Artillery and Rocket Artillery beside it"),
    ("wmd_blast_resistance", "Takes {}% less damage from a nuclear blast"),
    ("fallout_resistance", "Takes {}% less damage from nuclear fallout"),
    ("bireme/trader_guard_range", "Your Traders at sea within {} tiles of it cannot be plundered"),
    ("trader_guard_range", "Your Traders on land within {} tiles of it cannot be plundered"),
    ("free_promotion", "Starts with a free promotion"),
    ("unit_xp_pct", "Earns {}% more experience"),
];

/// What the engine gives one unit and no other. The lines with a figure the
/// rules hold are in [`own_words`].
fn engine_words(id: &str, spec: &UnitSpec) -> &'static [&'static str] {
    match id {
        "settler" => &[
            "Founds a new city, and is used up",
            "Takes 1 Population from the city that trains it, which must have 2 or more",
        ],
        "builder" => &[
            "Builds tile improvements, clears Woods, Rainforest and Marsh, and harvests bonus resources",
            "Each of these uses a charge, and the last one uses up the Builder",
        ],
        "trader" => &[
            "Runs one Trade Route between two cities, and leaves a road where it goes",
            "You can have as many as you have room for Trade Routes",
        ],
        "spy" => &[
            "Carries out secret missions in the cities of other players, or guards a city of yours against their Spies",
            "You can have only a few: some civics and technologies let you have one more",
        ],
        "missionary" => &[
            "Spreads its religion to a city it stands in or beside. Each time uses a charge, and the last one uses it up",
            "Cannot attack other religious units, but defends itself",
        ],
        "apostle" => &[
            "Spreads its religion to a city it stands in or beside. Each time uses a charge, and the last one uses it up",
            "Can attack the religious units of other religions",
            "Starts with a promotion of your choice",
            "With all its charges, it can instead be used up to add a belief to your religion, or at your Holy City to launch an Inquisition, which lets you buy Inquisitors",
        ],
        "guru" => &[
            "Each charge heals 40 damage to itself and to your religious units beside it",
            "Cannot attack other religious units, but defends itself",
        ],
        "inquisitor" => &[
            "Each charge removes 75% of the pressure of other religions from a city of yours it stands in",
            "Can attack the religious units of other religions",
            "Can be bought only after an Apostle of yours has launched an Inquisition",
        ],
        "warrior_monk" => &["Only for a religion with the Warrior Monks belief"],
        "nihang" => &[
            "Only the Suzerain of Lahore can buy it",
            "+15 Combat Strength for each of these you have in any city: a Barracks, an Armory and a Military Academy",
            "+5 Combat Strength against anti-cavalry units",
        ],
        "battering_ram" => &[
            "Beside a city, it lets your melee and anti-cavalry units do full damage to its walls",
            "No use against Medieval or Renaissance Walls, or once the defender has Steel",
        ],
        "siege_tower" => &[
            "Beside a city, it lets your melee and anti-cavalry units attack past its walls",
            "No use against Renaissance Walls, or once the defender has Steel",
        ],
        "military_engineer" => &[
            "A charge can instead add 20% of the cost of an Aqueduct, a Canal, a Dam or a Flood Barrier the city is building",
        ],
        "naturalist" => &["Creates one National Park, and is used up"],
        "great_general" => &[
            "Your land units of this person's era and the next have +5 Combat Strength within 2 tiles, and +1 Movement if they start their turn there",
            "Retiring them uses a charge, and gives what their own page under Great People says",
            "Goes back to your nearest city if an enemy walks onto their tile",
        ],
        "comandante_general" => &[
            "Only Simón Bolívar has them: one joins on the first turn of every era from the Classical on, ten in all",
            "Your land units have +5 Combat Strength within 2 tiles, which adds to a Great General's",
            "Retiring them uses their charge, and gives what the unit's panel says",
            "Goes back to your nearest city if an enemy walks onto their tile",
        ],
        "great_admiral" => &[
            "Your ships of this person's era and the next have +5 Combat Strength within 2 tiles, and +1 Movement if they start their turn there",
            "Retiring them uses a charge, and gives what their own page under Great People says",
            "Goes back to your nearest city if an enemy sails onto their tile",
        ],
        "archaeologist" => &[
            "Digs up an Artifact at an Antiquity Site or a Shipwreck, for the museum of the city that trained it",
        ],
        "rock_band" => &[
            "Plays concerts at the wonders and districts of other civilizations you are at peace with. Each brings Tourism, which counts toward a Culture Victory",
            "A bad concert can end the band. A great one makes it better",
            "Starts with a promotion of your choice",
        ],
        "aircraft_carrier" => &["Carries 2 aircraft, and more with promotions"],
        "spec_ops" => &[
            "Can drop by parachute onto land it sees: up to 7 tiles away from your own land, or 12 from in or beside a city, an Aerodrome or an Airstrip",
            "Can attack a support unit without fighting the unit that guards it",
        ],
        "giant_death_robot" => &["Fights both in melee and at range", "Crosses water, Ocean included, as if it were land"],
        "immortal" => &["Fights both in melee and at range"],
        "eagle_warrior" => &[
            "Can turn a unit it defeats into a Builder of yours: a 50% chance between equals, and 2.5% more for each point of Combat Strength it is ahead. Never a Barbarian",
        ],
        "sea_dog" => &[
            "Can capture a ship it defeats: a 50% chance between equals, and 2.5% more for each point of Combat Strength it is ahead. Never a Barbarian's",
        ],
        "war_cart" => &[
            "4 Movement when it starts its turn in a city or on flat land with no Woods, Rainforest or Marsh",
            "Anti-cavalry units have no bonus against it",
        ],
        "maryannu_chariot_archer" => &[
            "4 Movement when it starts its turn in a city or on flat land with no Woods, Rainforest or Marsh",
        ],
        "viking_longship" => &[
            "+1 Movement when it starts its turn on Coast or a Lake",
            "Enemy zones of control do not stop it",
            "Can raid the coast from the water, pillaging land beside it, with 3 Movement left; it then stays where it is that turn",
        ],
        "domrey" => &["Enemy units have to stop when they come beside it, as they do not for other siege units"],
        "janissary" => &["Training it takes 1 Population from a city you founded, if the city has 3 or more"],
        "llanero" => &[
            "+2 Combat Strength for each other Llanero of yours beside it",
            "Heals fully when a Comandante General beside it retires",
        ],
        "berserker" => &["+2 Movement when it starts its turn in enemy land", "+10 Combat Strength when it attacks"],
        "carolean" => &["+3 Combat Strength for each point of Movement it has not used this turn"],
        "cossack" => &["+5 Combat Strength when it fights in your own land or from a tile beside it"],
        "de_zeven_provincien" => &["+7 Combat Strength when it attacks a city or an Encampment"],
        "gaesatae" => &[
            "+10 Combat Strength against a unit whose own Combat Strength is higher",
            "+5 Combat Strength when it attacks a city or an Encampment",
        ],
        "hetairoi" => &["+5 Combat Strength when it attacks or defends within 1 tile of a Great General"],
        "highlander" => &["+5 Combat Strength when the fight is on Hills or in Woods"],
        "hulche" => &["+5 Combat Strength when it attacks a wounded unit"],
        "huszar" => &["+3 Combat Strength for each alliance you have"],
        "jong" => &["+5 Combat Strength while it escorts another unit"],
        "khevsureti" => &["+7 Combat Strength when the fight is on Hills"],
        "malon_raider" if spec.replaces.as_deref() == Some("courser") => &["+1 Movement when it starts its turn off Hills"],
        "malon_raider" => &["+5 Combat Strength when the fight is within 4 tiles of your land or an ally's"],
        "mountie" => &[
            "+5 Combat Strength within 2 tiles of a National Park, and 5 more if the park is yours",
        ],
        "p51_mustang" => &["+5 Combat Strength against fighter aircraft"],
        "sabum_kibittum" => &["+17 Combat Strength against light and heavy cavalry"],
        "u_boat" => &["+10 Combat Strength when the fight is on Ocean"],
        _ => &[],
    }
}

/// What the engine gives one unit by a figure in the rules.
fn own_words(rules: &Rules, id: &str) -> Vec<String> {
    let of = &rules.abilities;
    let strength = |amount: f64, when: &str| format!("{} Combat Strength {when}", signed(amount));
    match id {
        "military_engineer" => vec![
            format!(
                "Lays a road on its tile for a charge, until you have {}",
                title(&rules.railroad_tech())
            ),
            if rules.railroad_iron_only() {
                "From then on it lays railroads, for 1 Iron a tile. That uses no charge"
            } else {
                "From then on it lays railroads, for 1 Iron and 1 Coal a tile. That uses no charge"
            }
            .to_string(),
        ],
        "berserker" => vec![strength(
            of.unit_weak_when_defending,
            "when a melee attack hits it",
        )],
        "black_army" => vec![strength(
            of.black_army_adjacent_levy,
            "for each unit beside it that you hired from a city-state",
        )],
        "conquistador" => vec![strength(
            of.conquistador_specific_unit_combat,
            "with a religious unit of yours or an ally's on its tile or beside it",
        )],
        "digger" => vec![
            strength(of.digger_bonus_on_coast, "when the fight is on the coast"),
            strength(
                of.digger_non_domestic_bonus,
                "when the fight is outside your own land",
            ),
        ],
        "dromon" => vec![strength(
            of.dromon_combat_strength_against_units,
            "against units",
        )],
        "garde_imperiale" => vec![strength(
            of.garde_continent_combat,
            "when the fight is on your Capital's continent",
        )],
        "hoplite" => vec![strength(
            of.hoplite_neighbor_combat_modifier,
            "against units while another Hoplite of yours or an ally's is beside it",
        )],
        "hypaspist" => {
            vec![strength(
                of.hypaspist_siege_bonus,
                "when it attacks a city or an Encampment",
            )]
        }
        "redcoat" => vec![strength(
            of.redcoat_foreign_combat,
            "when the fight is not on your Capital's continent",
        )],
        "rough_rider" => {
            vec![strength(
                of.rough_rider_bonus_on_hills,
                "when the fight is on Hills",
            )]
        }
        "toa" => vec![strength(
            of.toa_negative_combat_modifier,
            "for enemy units beside it",
        )],
        "varu" => vec![strength(
            of.varu_negative_combat_modifier,
            "for enemy units beside it",
        )],
        _ => Vec::new(),
    }
}

/// The leader whose unit it is in Civilization VI, where his or her
/// civilization has others who train the ordinary one (`LEADER_UNITS`).
fn leader_of(id: &str) -> Option<&'static str> {
    Some(match id {
        "rough_rider" => "Teddy Roosevelt (Rough Rider)",
        "tagma" => "Basil II",
        "redcoat" => "Victoria",
        "viking_longship" => "Harald Hardrada",
        "janissary" => "Suleiman",
        _ => return None,
    })
}

/// What every unit of its kind can and cannot do.
fn kind_words(rules: &Rules, id: &str, spec: &UnitSpec) -> Vec<String> {
    let mut lines = Vec::new();
    let mut say = |line: &str| lines.push(line.to_string());
    let class = spec.promotion_class.as_str();
    let domain = spec.domain.as_deref();
    match class {
        "melee" => {
            let bonus = signed(rules.abilities.anti_spear);
            say(&format!(
                "{bonus} Combat Strength against anti-cavalry units"
            ));
        }
        "anti_cavalry" => say("+10 Combat Strength against cavalry"),
        "siege" => {
            say("Does full damage to walls, and has 17 less Bombard Strength against land units");
            if spec.effects.get("attack_after_move").is_none() {
                say("Cannot attack on a turn it has moved");
            }
        }
        "naval_raider" => {
            say("Enemies see it only from the next tile, or with a Destroyer, a Scout or a naval raider of their own");
            if spec.effects.get("advanced_coastal_raid").is_none() {
                say("Can raid the coast from the water, pillaging land beside it, with 3 Movement left; it then stays where it is that turn");
            }
        }
        "air_fighter" => {
            say("Can patrol, to meet enemy aircraft");
        }
        "air_bomber" => {
            say("Does full damage to walls, and has 17 less Bombard Strength against land units");
        }
        _ => {}
    }
    if spec.ranged_strength > 0.0 {
        say(match domain {
            Some("sea") => "Does half damage to walls",
            _ => "17 less Ranged Strength against cities, Encampments and ships, and half damage to walls",
        });
    }
    if spec.field_setup {
        say("Cannot attack on a turn it has moved");
    }
    if spec.clear_terrain_start_movement > 0.0 {
        say(&format!(
            "+{} Movement when it starts its turn in a city or on flat land with no Woods, Rainforest or Marsh",
            number(spec.clear_terrain_start_movement)
        ));
    }
    if spec.cavalry || class == "naval_raider" {
        say("Enemy zones of control do not stop it");
    }
    if domain == Some("sea") && matches!(spec.tech.as_deref(), Some("sailing" | "shipbuilding")) {
        // Norway's ships and boats cross it earlier (`Knarr`).
        let norse = spec.unique_to.as_deref() == Some("Norway");
        let needed = if norse { "Shipbuilding" } else { "Cartography" };
        say(&format!("Cannot enter Ocean until you have {needed}"));
    }
    if domain == Some("air") {
        say("Flies from a base and back to it: a City Center, an Aerodrome, an Airstrip or an Aircraft Carrier");
    }
    if spec.wmd_capable {
        say("Can deliver a Nuclear or Thermonuclear Device");
    }
    if spec.anti_air_strength > 0.0 {
        say("Shoots at enemy aircraft that attack its tile or a tile beside it");
    }
    if matches!(id, "destroyer" | "scout") {
        say("Sees enemy naval raiders, such as Privateers and Submarines, as far as it sees anything");
    }
    if !spec.earns_xp {
        say("Earns no experience");
    }
    if spec.class == "military" && !(spec.can_combine && spec.can_formations) {
        say("Cannot be joined with others into a Corps, an Army, a Fleet or an Armada");
    }
    if spec.class == "support" {
        say("Cannot fight. It can share a tile with a unit that guards it");
    }
    if id == "giant_death_robot" {
        lines.extend(robot_words(rules));
    }
    lines
}

/// What later technologies add to the Giant Death Robot.
fn robot_words(rules: &Rules) -> Vec<String> {
    [
        ("gdr_movement", "Movement"),
        ("gdr_armor", "Combat Strength when it is attacked"),
        (
            "gdr_ranged_vs_district",
            "Ranged Strength against cities and Encampments, and full damage to walls,",
        ),
        ("gdr_anti_air_strength", "Anti-Air Strength"),
    ]
    .into_iter()
    .flat_map(|(key, gains)| {
        let sources = rules.tree_effects.get(key);
        let techs = sources.into_iter().flat_map(|sources| &sources.techs);
        techs.map(move |(tech, amount)| {
            format!(
                "{} {gains} once you have {}",
                signed(*amount),
                title_in("techs", tech)
            )
        })
    })
    .collect()
}

/// Everything a unit does, one sentence each: its own first.
fn does(rules: &Rules, id: &str, spec: &UnitSpec) -> Vec<String> {
    let mut lines: Vec<String> = engine_words(id, spec)
        .iter()
        .map(|line| line.to_string())
        .collect();
    lines.extend(own_words(rules, id));
    for (key, amount) in spec.effects.iter() {
        if let Some(words) = words_for(id, key).filter(|words| !words.is_empty()) {
            let line = fill(words, *amount, &|other| spec.effects.get(other).copied());
            let line = line.replace("Takes 100% less damage", "Takes no damage");
            lines.push(match line.strip_prefix("2 times ") {
                Some(rest) => format!("Twice {rest}"),
                None => line,
            });
        }
    }
    lines.extend(kind_words(rules, id, spec));
    lines
}

fn words_for(id: &str, key: &str) -> Option<&'static str> {
    let own = format!("{id}/{key}");
    WORDS
        .iter()
        .find(|(known, _)| *known == own)
        .or_else(|| WORDS.iter().find(|(known, _)| *known == key))
        .map(|(_, words)| *words)
}

/// Whether nobody but Barbarians ever has it.
pub(super) fn is_barbarian(id: &str) -> bool {
    id.starts_with("barbarian_")
}

/// What a unit costs. A city never builds some of these: it buys them, and only
/// with Faith, at two Faith for each point of the ruleset's Production cost
/// (`Currency::per_production`).
fn cost(id: &str, spec: &UnitSpec) -> String {
    if is_barbarian(id) {
        return "None: only Barbarians have it".to_string();
    }
    if id == "comandante_general" {
        return "None: one joins with every era".to_string();
    }
    if matches!(id, "great_general" | "great_admiral") {
        return "Great Person points".to_string();
    }
    let faith = spec.class == "religious"
        || matches!(id, "naturalist" | "rock_band" | "warrior_monk" | "nihang");
    let (rate, currency) = if faith {
        (2.0, "Faith")
    } else {
        (1.0, "Production")
    };
    let mut cost = format!("{} {currency}", number(rate * spec.cost));
    if spec.cost_per_copy > 0.0 {
        cost += &format!(
            ", and {} more for each one you have had",
            number(rate * spec.cost_per_copy)
        );
    } else if spec.cost_progression_max_pct > 100.0 {
        let most = number(rate * spec.cost * spec.cost_progression_max_pct / 100.0);
        cost += &format!(", rising to {most} as you gain technologies and civics");
    }
    cost
}

/// What its page says after its cost and what unlocks it.
pub(super) fn unit_facts(rules: &Rules, id: &str, spec: &UnitSpec) -> Facts {
    let mut facts: Facts = Vec::new();
    let mut say = |label: &str, value: String| facts.push((label.to_string(), value));
    say("Movement", number(spec.moves));
    let attacks_afar = spec.ranged_strength > 0.0 || spec.bombard_strength > 0.0;
    for (label, amount) in [
        ("Combat Strength", spec.strength),
        ("Ranged Strength", spec.ranged_strength),
        ("Bombard Strength", spec.bombard_strength),
        (
            "Range",
            if attacks_afar {
                f64::from(spec.range)
            } else {
                0.0
            },
        ),
        ("Religious Strength", spec.religious_strength),
        ("Anti-Air Strength", spec.anti_air_strength),
        ("Charges", f64::from(spec.charges)),
    ] {
        if amount > 0.0 {
            say(label, number(amount));
        }
    }
    say("Sight", spec.sight.to_string());
    let resource = spec
        .requires_resource
        .as_ref()
        .map(|resource| title(resource));
    let mut upkeep = Vec::new();
    if spec.maintenance > 0.0 {
        upkeep.push(format!("{} Gold", number(spec.maintenance)));
    }
    if let Some(fuel) = resource
        .as_ref()
        .filter(|_| spec.resource_maintenance > 0.0)
    {
        upkeep.push(format!("{} {fuel}", number(spec.resource_maintenance)));
    }
    if !upkeep.is_empty() && !is_barbarian(id) {
        say("Maintenance", format!("{} a turn", upkeep.join(" and ")));
    }
    if let Some(resource) = resource {
        let amount = if spec.resource_cost > 0.0 {
            format!("{} ", number(spec.resource_cost))
        } else {
            String::new()
        };
        say("Requires", amount + &resource);
    }
    for place in spec.requires_building.iter().chain(&spec.requires_district) {
        say("Requires", format!("{} in the city", title(place)));
    }
    if !spec.requires_any_buildings.is_empty() {
        let choices = spec
            .requires_any_buildings
            .iter()
            .map(|place| title(place))
            .collect::<Vec<_>>();
        say("Requires", format!("{} in the city", choices.join(" or ")));
    }
    // The dig, the concert and the park have sentences of their own.
    let builds: Vec<String> = spec
        .builds
        .iter()
        .filter(|_| !matches!(id, "archaeologist" | "rock_band" | "naturalist"))
        .map(|improvement| title_in("improvements", improvement))
        .collect();
    if !builds.is_empty() {
        say("Builds", builds.join(", "));
    }
    for line in does(rules, id, spec) {
        say("Effect", line);
    }
    if let Some(next) = &spec.upgrade_to {
        say("Upgrades to", title_in("units", next));
    }
    let ends = spec
        .obsolete_tech
        .as_ref()
        .map(|tech| title_in("techs", tech));
    let ends = ends.or_else(|| {
        spec.obsolete_civic
            .as_ref()
            .map(|civic| title_in("civics", civic))
    });
    if let Some(ends) = ends {
        say(
            "Obsolete",
            format!("Cannot be trained once you have {ends}"),
        );
    }
    facts
}

/// The facts that come first: what it costs.
pub(super) fn cost_fact(id: &str, spec: &UnitSpec) -> (String, String) {
    ("Cost".to_string(), cost(id, spec))
}

/// Whether the leader who plays the civilization here trains the unit. America is
/// Lincoln's, and Rough Riders are one of the two Teddy Roosevelts'.
pub(super) fn trained_here(id: &str) -> bool {
    id != "rough_rider"
}

/// Whose unit it is.
pub(super) fn owner_words(id: &str, civ: &str) -> String {
    match leader_of(id) {
        Some(leader) if trained_here(id) => format!("{civ}. In Civ 6, only under {leader}"),
        Some(leader) => format!(
            "{civ}. In Civ 6, only under {leader}, so not here, where Abraham Lincoln leads it"
        ),
        None => civ.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(id: &str) -> Vec<String> {
        let rules = Rules::shipped();
        let spec = &rules.units[id];
        std::iter::once(cost_fact(id, spec))
            .chain(unit_facts(&rules, id, spec))
            .map(|(label, value)| format!("{label}: {value}"))
            .collect()
    }

    fn says(id: &str, line: &str) {
        let page = page(id);
        assert!(
            page.iter().any(|known| known == line),
            "{id}: no {line:?} in {page:#?}"
        );
    }

    #[test]
    fn every_effect_of_a_unit_has_words() {
        let rules = Rules::shipped();
        for (id, spec) in &rules.units {
            for (key, _) in spec.effects.iter() {
                assert!(words_for(id, key).is_some(), "{id}: no words for {key}");
            }
            for line in does(&rules, id, spec) {
                assert!(!line.contains(['{', '}']), "{id}: {line}");
                assert!(!line.contains("+0"), "{id}: {line}");
            }
        }
    }

    #[test]
    fn every_sentence_is_for_a_unit_the_rules_have() {
        let rules = Rules::shipped();
        for (key, _) in WORDS {
            let used = rules.units.iter().any(|(id, spec)| {
                spec.effects
                    .iter()
                    .any(|(own, _)| *own == *key || format!("{id}/{own}") == *key)
            });
            assert!(used, "no unit has {key}");
        }
    }

    #[test]
    fn the_engineer_and_research_agree_on_railroad_materials_and_unlock() {
        use crate::setup::BaseRuleset;
        for base in [
            BaseRuleset::Civ6,
            BaseRuleset::Bbg,
            BaseRuleset::CplPractice,
        ] {
            let rules = Rules::base(base);
            let lines = does(
                &rules,
                "military_engineer",
                &rules.units["military_engineer"],
            );
            let words = super::super::work::tree_words(&rules);
            let (unlock, other) = if base.uses_bbg() {
                ("scientific_theory", "steam_power")
            } else {
                ("steam_power", "scientific_theory")
            };
            assert!(lines.iter().any(|line| line.contains(&title(unlock))));
            assert!(!words
                .get(other)
                .is_some_and(|card| card.values().any(|line| line.contains("railroads"))));
            let tech = &words[unlock];
            for card in [lines, tech.values().cloned().collect()] {
                let cost: Vec<_> = card
                    .iter()
                    .filter(|line| line.contains("railroads"))
                    .collect();
                assert_eq!(cost.len(), 1);
                assert!(cost[0].contains("1 Iron"));
                assert_eq!(cost[0].contains("1 Coal"), !base.uses_bbg());
            }
        }
    }

    #[test]
    fn the_league_raider_page_drops_stock_pillaging_and_combat() {
        use crate::setup::BaseRuleset;
        for base in [
            BaseRuleset::Civ6,
            BaseRuleset::Bbg,
            BaseRuleset::CplPractice,
        ] {
            let rules = Rules::base(base);
            let lines = does(&rules, "malon_raider", &rules.units["malon_raider"]);
            let shows = |words: &str| lines.iter().any(|line| line.contains(words));
            assert_eq!(shows("Pillages for 1"), !base.uses_bbg());
            assert_eq!(shows("+5 Combat Strength"), !base.uses_bbg());
            assert_eq!(shows("+1 Movement when it starts"), base.uses_bbg());
            assert_eq!(shows("Starts with a free promotion"), base.uses_bbg());
        }
    }

    #[test]
    fn a_unit_says_what_is_special_about_it() {
        says("hoplite", "Effect: +10 Combat Strength against units while another Hoplite of yours or an ally's is beside it");
        says("hoplite", "Effect: +10 Combat Strength against cavalry");
        says(
            "medic",
            "Effect: Your fighting units beside it heal 20 more a turn",
        );
        says(
            "toa",
            "Effect: -5 Combat Strength for enemy units beside it",
        );
        says("toa", "Builds: Pā");
        says("hypaspist", "Effect: 1.5 times the usual Support bonus, the strength a defender gets from your units beside it");
        says(
            "giant_death_robot",
            "Effect: +3 Movement once you have Cybernetics",
        );
        says(
            "domrey",
            "Effect: Can attack on a turn it has moved, as other siege units cannot",
        );
        assert!(!page("domrey")
            .iter()
            .any(|line| line.contains("Cannot attack")));
        says("immortal", "Effect: 17 less Ranged Strength against cities, Encampments and ships, and half damage to walls");
        says("impi", "Effect: Twice the usual Flanking bonus, the strength an attacker gets from your units beside its target");
        says(
            "giant_death_robot",
            "Effect: Takes no damage from nuclear fallout",
        );
        says(
            "viking_longship",
            "Effect: Cannot enter Ocean until you have Shipbuilding",
        );
        says("hwacha", "Effect: Cannot attack on a turn it has moved");
    }

    #[test]
    fn a_unit_says_what_it_takes_to_have_one() {
        says(
            "settler",
            "Cost: 80 Production, and 30 more for each one you have had",
        );
        says(
            "missionary",
            "Cost: 150 Faith, and 12 more for each one you have had",
        );
        says("missionary", "Requires: Shrine in the city");
        says(
            "nihang",
            "Cost: 200 Faith, rising to 800 as you gain technologies and civics",
        );
        says("barbarian_horseman", "Cost: None: only Barbarians have it");
        says("swordsman", "Requires: 20 Iron");
        says("infantry", "Maintenance: 6 Gold and 1 Oil a turn");
        says("catapult", "Range: 2");
        says("warrior", "Upgrades to: Swordsman");
        says(
            "warrior",
            "Obsolete: Cannot be trained once you have Gunpowder",
        );
        assert_eq!(
            owner_words("redcoat", "England"),
            "England. In Civ 6, only under Victoria"
        );
        assert_eq!(owner_words("hoplite", "Greece"), "Greece");
        assert_eq!(
            owner_words("rough_rider", "America"),
            "America. In Civ 6, only under Teddy Roosevelt (Rough Rider), so not here, where \
             Abraham Lincoln leads it"
        );
        assert_eq!(Rules::shipped().civs["America"].leader, "Abraham Lincoln");
    }
}
