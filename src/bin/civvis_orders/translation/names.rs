//! CIVVIS's names in Civilization VI's spelling.
//!
//! The mod looks each name up in the game's own tables and refuses one it cannot
//! find, so a wrong spelling costs the order and is reported as `unknown_<NAME>`.
//! Most names only need a prefix and capitals; the tables hold the rest. Every
//! entry was read from the shipped database, not inferred from the display name,
//! and `civ6_name_audit` checks every name the rules hold.
//!
//! One table, one formatter: a caller that writes `DISTRICT_{}` for itself loses
//! the exceptions, which has cost live games their Government Plazas, wonders and
//! repairs in turn. The way back is `mirror::civvis_node_name` and its neighbours;
//! keep each pair the inverse of the other.

use civvis::game::{Game, Item};
use civvis::hex;
use civvis::name::Name;

/// `tools/civ6_unit_glyphs.py` reads this table out of the source, so that the
/// unit pictures and the orders cannot disagree.
pub(crate) fn civ6_unit_type(name: &Name) -> String {
    let id = match name.as_str() {
        "bireme" => "PHOENICIA_BIREME",
        "tagma" => "BYZANTINE_TAGMA",
        "legion" => "ROMAN_LEGION",
        "nau" => "PORTUGUESE_NAU",
        "hoplite" => "GREEK_HOPLITE",
        "eagle_warrior" => "AZTEC_EAGLE_WARRIOR",
        "war_cart" => "SUMERIAN_WAR_CART",
        "pitati_archer" => "NUBIAN_PITATI",
        "maryannu_chariot_archer" => "EGYPTIAN_CHARIOT_ARCHER",
        "saka_horse_archer" => "SCYTHIAN_HORSE_ARCHER",
        "keshig" => "MONGOLIAN_KESHIG",
        "winged_hussar" => "POLISH_HUSSAR",
        "oromo_cavalry" => "ETHIOPIAN_OROMO_CAVALRY",
        "llanero" => "COLOMBIAN_LLANERO",
        "toa" => "MAORI_TOA",
        "crouching_tiger" => "CHINESE_CROUCHING_TIGER",
        "gaesatae" => "GAUL_GAESATAE",
        "samurai" => "JAPANESE_SAMURAI",
        "hypaspist" => "MACEDONIAN_HYPASPIST",
        "varu" => "INDIAN_VARU",
        "mandekalu_cavalry" => "MALI_MANDEKALU_CAVALRY",
        "cossack" => "RUSSIAN_COSSACK",
        "rough_rider" => "AMERICAN_ROUGH_RIDER",
        "voi_chien" => "VIETNAMESE_VOI_CHIEN",
        "nihang" => "LAHORE_NIHANG",
        "mamluk" => "ARABIAN_MAMLUK",
        "sabum_kibittum" => "BABYLONIAN_SABUM_KIBITTUM",
        "minas_geraes" => "BRAZILIAN_MINAS_GERAES",
        "dromon" => "BYZANTINE_DROMON",
        "mountie" => "CANADA_MOUNTIE",
        "okihtcitaw" => "CREE_OKIHTCITAW",
        "viking_longship" => "NORWEGIAN_LONGSHIP",
        "sea_dog" => "ENGLISH_SEADOG",
        "redcoat" => "ENGLISH_REDCOAT",
        "garde_imperiale" => "FRENCH_GARDE_IMPERIALE",
        "khevsureti" => "GEORGIAN_KHEVSURETI",
        "u_boat" => "GERMAN_UBOAT",
        "huszar" => "HUNGARY_HUSZAR",
        "black_army" => "HUNGARY_BLACK_ARMY",
        "warakaq" => "INCA_WARAKAQ",
        "jong" => "INDONESIAN_JONG",
        "domrey" => "KHMER_DOMREY",
        "hwacha" => "KOREAN_HWACHA",
        "hetairoi" => "MACEDONIAN_HETAIROI",
        "malon_raider" => "MAPUCHE_MALON_RAIDER",
        "hulche" => "MAYAN_HULCHE",
        "berserker" => "NORWEGIAN_BERSERKER",
        "barbary_corsair" => "OTTOMAN_BARBARY_CORSAIR",
        "janissary" => "SULEIMAN_JANISSARY",
        "immortal" => "PERSIAN_IMMORTAL",
        "highlander" => "SCOTTISH_HIGHLANDER",
        "conquistador" => "SPANISH_CONQUISTADOR",
        "carolean" => "SWEDEN_CAROLEAN",
        "impi" => "ZULU_IMPI",
        "p51_mustang" => "AMERICAN_P51",
        "anti_air_gun" => "ANTIAIR_GUN",
        other => return format!("UNIT_{}", other.to_ascii_uppercase()),
    };
    format!("UNIT_{id}")
}

/// The verb of a Builder's work: an improvement by name, or the native operation
/// for the works that are no row of the game's Improvements table
/// (`Base/Assets/Gameplay/Data/UnitOperations.xml:23`, `:32`, `:35`). Sent as an
/// improvement, a chop finds no row and the host picks an improvement of its own.
pub(crate) fn civ6_improve_verb(improvement: &Name) -> String {
    match improvement.as_str() {
        "archaeological_dig" | "shipwreck_excavation" => "EXCAVATE".to_string(),
        "national_park" => "DESIGNATE_PARK".to_string(),
        "chop_woods" | "chop_rainforest" | "clear_marsh" => "REMOVE_FEATURE".to_string(),
        "harvest_resource" => "HARVEST_RESOURCE".to_string(),
        "plant_woods" => "PLANT_FOREST".to_string(),
        _ => format!("IMPROVE:{}", civ6_improvement_type(improvement)),
    }
}

pub(crate) fn civ6_improvement_type(name: &Name) -> String {
    let id = match name.as_str() {
        "seaside_resort" => "BEACH_RESORT",
        "qhapaq_nan" => "MOUNTAIN_ROAD",
        "nubian_pyramid" => "PYRAMID",
        other => return format!("IMPROVEMENT_{}", other.to_ascii_uppercase()),
    };
    format!("IMPROVEMENT_{id}")
}

/// Buildings and wonders: a wonder is a building in Civilization VI.
///
/// The three walls go by internal names, and the buildings of the Government Plaza
/// by their tier or their subject (`gov_culture` is the National History Museum).
/// Forty-five live games past turn 150 finished no Museum at all while
/// `BUILDING_ART_MUSEUM` went out unmapped.
pub(crate) fn civ6_building_type(name: &Name) -> String {
    let id = match name.as_str() {
        "ancient_walls" => "WALLS",
        "medieval_walls" => "CASTLE",
        "renaissance_walls" => "STAR_FORT",
        "art_museum" => "MUSEUM_ART",
        "archaeological_museum" => "MUSEUM_ARTIFACT",
        "oil_power_plant" => "FOSSIL_FUEL_POWER_PLANT",
        "nuclear_power_plant" => "POWER_PLANT",
        "mausoleum_at_halicarnassus" => "HALICARNASSUS_MAUSOLEUM",
        "statue_of_liberty" => "STATUE_LIBERTY",
        "university_of_sankore" => "UNIVERSITY_SANKORE",
        "audience_chamber" => "GOV_TALL",
        "ancestral_hall" => "GOV_WIDE",
        "warlords_throne" => "GOV_CONQUEST",
        "foreign_ministry" => "GOV_CITYSTATES",
        "grand_masters_chapel" => "GOV_FAITH",
        "intelligence_agency" => "GOV_SPIES",
        "national_history_museum" => "GOV_CULTURE",
        "royal_society" => "GOV_SCIENCE",
        "war_department" => "GOV_MILITARY",
        other => return format!("BUILDING_{}", other.to_ascii_uppercase()),
    };
    format!("BUILDING_{id}")
}

pub(crate) fn civ6_district_type(name: &Name) -> String {
    let id = match name.as_str() {
        "theater_square" => "THEATER",
        "government_plaza" => "GOVERNMENT",
        "water_park" => "WATER_ENTERTAINMENT_COMPLEX",
        // Brazil's Water Park, a Street Carnival on the water.
        "copacabana" => "WATER_STREET_CARNIVAL",
        other => return format!("DISTRICT_{}", other.to_ascii_uppercase()),
    };
    format!("DISTRICT_{id}")
}

/// `Beliefs.xml:141` leaves out the article.
pub(crate) fn civ6_belief_type(name: &Name) -> String {
    match name.as_str() {
        "defender_of_the_faith" => "BELIEF_DEFENDER_OF_FAITH".to_string(),
        other => format!("BELIEF_{}", other.to_ascii_uppercase()),
    }
}

/// Civilization VI names a district's project after the district; CIVVIS names it
/// after what it does. `repair_encampment` has no row to go to: the host repairs an
/// Encampment when the district is ordered again, which is `Item::Repair`.
pub(crate) fn civ6_project_type(name: &Name) -> String {
    let id = match name.as_str() {
        "campus_research_grants" => "ENHANCE_DISTRICT_CAMPUS",
        "commercial_hub_investment" => "ENHANCE_DISTRICT_COMMERCIAL_HUB",
        "encampment_training" => "ENHANCE_DISTRICT_ENCAMPMENT",
        "harbor_shipping" => "ENHANCE_DISTRICT_HARBOR",
        "holy_site_prayers" => "ENHANCE_DISTRICT_HOLY_SITE",
        "industrial_zone_logistics" => "ENHANCE_DISTRICT_INDUSTRIAL_ZONE",
        "theater_square_festival" => "ENHANCE_DISTRICT_THEATER",
        "exoplanet_expedition" => "LAUNCH_EXOPLANET_EXPEDITION",
        "launch_mars_colony" => "LAUNCH_MARS_BASE",
        "terrestrial_laser_station" => "TERRESTRIAL_LASER",
        "lagrange_laser_station" => "ORBITAL_LASER",
        other => return format!("PROJECT_{}", other.to_ascii_uppercase()),
    };
    format!("PROJECT_{id}")
}

/// What a city is asked to build, or `None` for work that needs the board
/// ([`civ6_live_build_name`]).
pub(crate) fn civ6_build_name(item: &Item) -> Option<String> {
    match item {
        Item::Unit { unit } => Some(civ6_unit_type(unit)),
        Item::Building { building } => Some(civ6_building_type(building)),
        Item::District { district, .. } => Some(civ6_district_type(district)),
        Item::Wonder { wonder, .. } => Some(civ6_building_type(wonder)),
        Item::Project { project } => Some(civ6_project_type(project)),
        Item::Product { product } => Some(format!(
            "PROJECT_CREATE_CORPORATION_PRODUCT_{}",
            product.as_str().to_ascii_uppercase()
        )),
        _ => None,
    }
}

/// [`civ6_build_name`] for city `cid` of this board, and repairs: the host repairs a
/// pillaged district when its type is ordered again, so the type is read from the
/// plot. It has no `PROJECT_REPAIR_*`.
pub(crate) fn civ6_live_build_name(item: &Item, game: &Game, cid: u32) -> Option<String> {
    match item {
        // A Water Park has rows of its own for these two, and the host offers a city
        // no other. The two districts never stand in one city.
        Item::Project { project }
            if matches!(project.as_str(), "bread_and_circuses" | "carnival")
                && game.cities.get(&cid).is_some_and(|city| {
                    game.city_has_district_family(city, civvis::name!("water_park"))
                }) =>
        {
            Some(format!(
                "PROJECT_WATER_{}",
                project.as_str().to_ascii_uppercase()
            ))
        }
        // The City Center is no `tile.district` on this board: the plot says it.
        Item::Repair { repair, pos } if repair == "district" && game.city_at(*pos).is_some() => {
            Some("DISTRICT_CITY_CENTER".to_string())
        }
        Item::Repair { repair, pos } if repair == "district" => game
            .map
            .get(*pos)
            .and_then(|tile| tile.district.as_ref())
            .map(civ6_district_type),
        Item::Repair { repair, .. } => Some(civ6_building_type(repair)),
        _ => civ6_build_name(item),
    }
}

/// The plot chosen for a district or a wonder, in the host's offset coordinates.
pub(crate) fn civ6_build_pos(item: &Item) -> Option<(i32, i32)> {
    match item {
        Item::District { pos, .. } | Item::Wonder { pos, .. } => {
            Some(hex::axial_to_offset(pos.0, pos.1))
        }
        _ => None,
    }
}

/// The type the diplomacy screen sets on an alliance
/// (`DiplomacyActionView_Expansion1.lua:149-217`). `None` for a kind it has no name
/// for, which is then skipped rather than asked blind.
pub(crate) fn civ6_alliance_type(kind: &str) -> Option<&'static str> {
    match kind {
        "research" => Some("ALLIANCE_RESEARCH"),
        "cultural" => Some("ALLIANCE_CULTURAL"),
        "religious" => Some("ALLIANCE_RELIGIOUS"),
        "military" => Some("ALLIANCE_MILITARY"),
        "economic" => Some("ALLIANCE_ECONOMIC"),
        _ => None,
    }
}

/// Of 77 technologies only the Wheel has an article on the host's side, and civics
/// differ nowhere, so this is a list and not a rule.
pub(crate) fn civ6_tech_name(civvis: &str) -> String {
    match civvis {
        "wheel" => "TECH_THE_WHEEL".to_string(),
        other => format!("TECH_{}", other.to_ascii_uppercase()),
    }
}

pub(crate) fn civ6_civic_name(civvis: &str) -> String {
    format!("CIVIC_{}", civvis.to_ascii_uppercase())
}

pub(crate) fn civ6_government_name(government: &Name) -> String {
    format!("GOVERNMENT_{}", government.as_str().to_ascii_uppercase())
}

pub(crate) fn civ6_great_person_class(kind: &str) -> String {
    format!("GREAT_PERSON_CLASS_{}", kind.to_ascii_uppercase())
}

/// The inverse of `mirror::civvis_dedication_name`.
pub(crate) fn civ6_dedication_name(civvis: &str) -> Option<&'static str> {
    Some(match civvis {
        "monumentality" => "COMMEMORATION_INFRASTRUCTURE",
        "pen_brush_and_voice" => "COMMEMORATION_CULTURAL",
        "free_inquiry" => "COMMEMORATION_SCIENTIFIC",
        "exodus_of_the_evangelists" => "COMMEMORATION_RELIGIOUS",
        "hic_sunt_dracones" => "COMMEMORATION_EXPLORATION",
        "reform_the_coinage" => "COMMEMORATION_ECONOMIC",
        "to_arms" => "COMMEMORATION_MILITARY",
        "heartbeat_of_steam" => "COMMEMORATION_INDUSTRIAL",
        "bodyguard_of_lies" => "COMMEMORATION_ESPIONAGE",
        "sky_and_stars" => "COMMEMORATION_AERONAUTICAL",
        "wish_you_were_here" => "COMMEMORATION_TOURISM",
        "automaton_warfare" => "COMMEMORATION_AUTOMATON",
        _ => return None,
    })
}

/// Soldiers' and spies' promotions. Civilization VI puts the class of a spy's
/// promotion in its name (`PROMOTION_SPY_SMEAR_CAMPAIGN`), and a monk's; the list of
/// spy promotions is the engine's own.
pub(crate) fn civ6_unit_promotion_name(civvis: &str) -> String {
    if civvis == "guerrilla_leader" {
        // One `r`, in `Expansion1_UnitPromotions.xml`.
        return "PROMOTION_SPY_GUERILLA_LEADER".to_string();
    }
    if Game::SPY_PROMOTIONS.contains(&civvis) {
        return format!("PROMOTION_SPY_{}", civvis.to_ascii_uppercase());
    }
    let suffix = match civvis {
        "cobra_strike" | "dancing_crane" | "disciples" | "exploding_palms" | "shadow_strike"
        | "sweeping_wind" | "twilight_veil" => {
            format!("MONK_{}", civvis.to_ascii_uppercase())
        }
        "supercarrier" => "SUPER_CARRIER".to_string(),
        "goes_to_11" => "GOES_TO".to_string(),
        "pop_star" => "POP".to_string(),
        "surf_band" => "SURF_ROCK".to_string(),
        other => other.to_ascii_uppercase(),
    };
    format!("PROMOTION_{suffix}")
}
