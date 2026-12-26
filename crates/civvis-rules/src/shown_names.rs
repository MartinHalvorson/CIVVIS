//! The names Civilization VI prints where an id's own words are not them.
//!
//! A ruleset id is snake_case, and most read right with a capital on each
//! word. These do not: small words and accents ("Code of Laws", "Château"),
//! and ids that never were the name ("Ngao Mbeba" is `kongo_shield_bearer`,
//! "Space Tourism" is `future_counter_culture`). Read on 2026-12-25 from the
//! installed game's English text (`Text/en_US`, base game, expansions and
//! civilization packs, its scenarios left out); the nine `gov_` cards are
//! named as `data/policies.json` names them.
//!
//! `pedia::title` answers from here first, and `GET /rules` serves the table
//! as `names`, which the page's `titleCase` reads.

/// Id and name, in byte order of the id. Three civics share an id with a
/// government of another name: those stand under `civics/`.
pub const SHOWN_NAMES: &[(&str, &str)] = &[
    ("advanced_ai", "Advanced AI"),
    ("alcazar", "Alcázar"),
    (
        "amundsen_scott_research_station",
        "Amundsen-Scott Research Station",
    ),
    ("ancient_tower_defense", "Barricade"),
    ("ancient_trap_defense", "Trap"),
    ("anti_air_gun", "Anti-Air Gun"),
    ("anti_cavalry", "Anti-Cavalry"),
    ("at_crew", "AT Crew"),
    ("barbarian_camp", "Barbarian Outpost"),
    ("biosphere", "Biosphère"),
    ("bodyguard_of_lies", "Bodyguard of Lies"),
    ("bread_and_circuses", "Bread and Circuses"),
    ("burning_forest", "Burning Woods"),
    ("burning_jungle", "Burning Rainforest"),
    ("burnt_forest", "Burnt Woods"),
    ("burnt_jungle", "Burnt Rainforest"),
    ("casa_de_contratacion", "Casa de Contratación"),
    ("chateau", "Château"),
    ("citadel_of_god", "Citadel of God"),
    ("civics/corporate_libertarianism", "Venture Politics"),
    ("civics/digital_democracy", "Distributed Sovereignty"),
    ("civics/synthetic_technocracy", "Optimization Imperative"),
    ("cliffs_of_dover", "Cliffs of Dover"),
    ("code_of_laws", "Code of Laws"),
    ("convert_reactor_to_coal", "Convert to Coal Power"),
    ("convert_reactor_to_oil", "Convert to Oil Power"),
    ("convert_reactor_to_uranium", "Convert to Nuclear Power"),
    ("corvee", "Corvée"),
    ("cothon_capital_move", "Move Capital"),
    ("cross_cultural_dialogue", "Cross-Cultural Dialogue"),
    ("dance_of_the_aurora", "Dance of the Aurora"),
    ("dar_e_mehr", "Dar-e Mehr"),
    ("de_zeven_provincien", "De Zeven Provinciën"),
    ("defender_of_the_faith", "Defender of the Faith"),
    ("defense_of_motherland", "Defense of the Motherland"),
    ("drama_poetry", "Drama and Poetry"),
    ("estadio_do_maracana", "Estádio do Maracanã"),
    ("exodus_of_the_evangelists", "Exodus of the Evangelists"),
    ("eye_of_the_sahara", "Eye of the Sahara"),
    ("eyjafjallajokull", "Eyjafjallajökull"),
    ("feed_the_world", "Feed the World"),
    ("finest_hour", "Their Finest Hour"),
    ("five_year_plan", "Five-Year Plan"),
    ("floodplains", "Desert Floodplains"),
    ("forest", "Woods"),
    ("fountain_of_youth", "Fountain of Youth"),
    ("future_counter_culture", "Space Tourism"),
    ("future_counter_diplomatic", "Rabblerousing"),
    ("future_counter_domination", "Global Coalition"),
    ("future_counter_science", "Non-State Actors"),
    ("future_victory_culture", "Hallyu"),
    ("future_victory_diplomatic", "Diplomatic Capital"),
    ("future_victory_domination", "Integrated Attack Logistics"),
    ("future_victory_science", "Aerospace Contractors"),
    ("galapagos_islands", "Galápagos Islands"),
    ("games_recreation", "Games and Recreation"),
    ("garde_imperiale", "Garde Impériale"),
    ("giants_causeway", "Giant's Causeway"),
    ("god_of_craftsmen", "God of Craftsmen"),
    ("god_of_healing", "God of Healing"),
    ("god_of_the_forge", "God of the Forge"),
    ("god_of_the_open_sky", "God of the Open Sky"),
    ("god_of_the_sea", "God of the Sea"),
    ("god_of_war", "God of War"),
    ("goddess_of_festivals", "Goddess of Festivals"),
    ("goddess_of_fire", "Fire Goddess"),
    ("goddess_of_the_hunt", "Goddess of the Hunt"),
    ("goes_to_11", "Goes to 11"),
    ("goody_hut", "Tribal Village"),
    ("gov_autocracy", "Autocratic Legacy"),
    ("gov_classical_republic", "Republican Legacy"),
    ("gov_communism", "Communist Legacy"),
    ("gov_democracy", "Democratic Legacy"),
    ("gov_fascism", "Fascist Legacy"),
    ("gov_merchant_republic", "Mercantile Legacy"),
    ("gov_monarchy", "Monarchic Legacy"),
    ("gov_oligarchy", "Oligarchic Legacy"),
    ("gov_theocracy", "Theocratic Legacy"),
    ("grand_masters_chapel", "Grand Master's Chapel"),
    ("grande_armee", "Grande Armée"),
    ("ha_long_bay", "Hạ Long Bay"),
    ("heartbeat_of_steam", "Heartbeat of Steam"),
    ("hold_the_line", "Hold the Line"),
    ("hulche", "Hul'che"),
    ("huszar", "Huszár"),
    ("ik_kil", "Ik-Kil"),
    ("jungle", "Rainforest"),
    ("just_war", "Crusade"),
    ("khass_oda_bashi", "Khass-Oda-Bashi"),
    ("khevsureti", "Khevsur"),
    ("kilimanjaro", "Mount Kilimanjaro"),
    ("kongo_shield_bearer", "Ngao Mbeba"),
    ("kotoku_in", "Kotoku-in"),
    (
        "lady_of_the_reeds_and_marshes",
        "Lady of the Reeds and Marshes",
    ),
    ("laissez_faire", "Laissez-Faire"),
    ("letters_of_marque", "Letters of Marque"),
    ("levee_en_masse", "Levée en Masse"),
    ("license_to_kill", "License to Kill"),
    ("lijia_faith", "Lijia (Faith)"),
    ("lijia_food", "Lijia (Food)"),
    ("lijia_gold", "Lijia (Gold)"),
    ("line_of_battle", "Line of Battle"),
    ("malon_raider", "Malón Raider"),
    ("man_at_arms", "Man-At-Arms"),
    ("maori_pa", "Pā"),
    ("mausoleum_at_halicarnassus", "Mausoleum at Halicarnassus"),
    ("meteor_goody", "Meteor Site"),
    ("mobile_sam", "Mobile SAM"),
    ("modern_at", "Modern AT"),
    ("modern_tower_defense", "Reinforced Barricade"),
    ("modern_trap_defense", "Modernized Trap"),
    ("mont_st_michel", "Mont St. Michel"),
    ("monument_to_the_gods", "Monument to the Gods"),
    ("mound", "Cahokia Mounds"),
    ("open_air_museum", "Open-Air Museum"),
    ("opera_ballet", "Opera and Ballet"),
    ("orszaghaz", "Országház"),
    ("p51_mustang", "P-51 Mustang"),
    ("paititi", "Païtiti"),
    ("parks_and_recreation", "Parks and Recreation"),
    ("pen_brush_and_voice", "Pen, Brush, and Voice"),
    ("pike_and_shot", "Pike and Shot"),
    ("pitati_archer", "Pítati Archer"),
    ("qhapaq_nan", "Qhapaq Ñan"),
    ("queens_bibliotheque", "Queen's Bibliotheque"),
    ("recommission_reactor", "Recommission Nuclear Reactor"),
    ("reform_the_coinage", "Reform the Coinage"),
    ("rock_hewn_church", "Rock-Hewn Church"),
    ("sahara_el_beyda", "Sahara el Beyda"),
    ("sky_and_stars", "Sky and Stars"),
    ("spiking_the_guns", "Spiking the Guns"),
    ("st_basils_cathedral", "St. Basil's Cathedral"),
    ("statue_of_liberty", "Statue of Liberty"),
    ("statue_of_zeus", "Statue of Zeus"),
    ("temple_artemis", "Temple of Artemis"),
    ("thanh", "Thành"),
    ("to_arms", "To Arms!"),
    ("torre_de_belem", "Torre de Belém"),
    ("torres_del_paine", "Torres del Paine"),
    ("tsingy_de_bemaraha", "Tsingy de Bemaraha"),
    ("u_boat", "U-Boat"),
    ("university_of_sankore", "University of Sankore"),
    ("vesuvius", "Mount Vesuvius"),
    ("voi_chien", "Voi Chiến"),
    ("walls", "Ancient Walls"),
    ("war_cart", "War-Cart"),
    ("warakaq", "Warak’aq"),
    ("warlords_throne", "Warlord's Throne"),
    ("wars_of_religion", "Wars of Religion"),
];

/// The name the game prints for `id`, where it is not the id's own words.
pub fn shown_name(id: &str) -> Option<&'static str> {
    SHOWN_NAMES
        .binary_search_by(|(key, _)| (*key).cmp(id))
        .ok()
        .map(|at| SHOWN_NAMES[at].1)
}

#[cfg(test)]
mod tests {
    use super::{shown_name, SHOWN_NAMES};

    #[test]
    fn the_table_is_in_order_and_answers() {
        assert!(SHOWN_NAMES.windows(2).all(|pair| pair[0].0 < pair[1].0));
        assert_eq!(shown_name("code_of_laws"), Some("Code of Laws"));
        assert_eq!(shown_name("kongo_shield_bearer"), Some("Ngao Mbeba"));
        assert_eq!(shown_name("warrior"), None);
    }
}
