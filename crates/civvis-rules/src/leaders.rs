//! The 77 leaders of Civilization VI, each with the civilization he or she leads.
//!
//! `data/civs.json` names one leader for each civilization, who plays it when a
//! game names nobody. A player of Civilization VI picks a leader, not a
//! civilization, and nineteen of the fifty have more than one. This table is
//! what a seat may be given instead: [`find`] reads a name or a host type.
//!
//! The pairs are `CivilizationLeaders` of the shipped tables. The names are those
//! of the game's own leader list (`data/civ6_leader_picker_labels.json`), but for
//! the first leader of a civilization the one in `data/civs.json`. Eleanor and
//! Kublai Khan lead two civilizations each, and the game keeps a type for either.

use crate::leader_roster::{self, LeaderPool};
use serde::Serialize;

/// One leader.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Leader {
    /// The civilization's name in `data/civs.json`.
    pub civ: &'static str,
    /// The type of the shipped tables, which the rules for one leader ask for.
    pub host: &'static str,
    /// What the game calls the leader.
    #[serde(rename = "leader")]
    pub name: &'static str,
    /// What he or she can do, after the ability's name, in the words of a `note`
    /// in `data/civs.json`. The leader named there has it there, and `""` here.
    pub note: &'static str,
}

const fn first(civ: &'static str, host: &'static str, name: &'static str) -> Leader {
    other(civ, host, name, "")
}

const fn other(
    civ: &'static str,
    host: &'static str,
    name: &'static str,
    note: &'static str,
) -> Leader {
    Leader {
        civ,
        host,
        name,
        note,
    }
}

/// Every leader, by civilization. The first of each is the one who plays it when
/// nobody is named.
pub const LEADERS: [Leader; 77] = [
    first("America", "LEADER_ABRAHAM_LINCOLN", "Abraham Lincoln"),
    other(
        "America",
        "LEADER_T_ROOSEVELT",
        "Teddy Roosevelt (Bull Moose)",
        "Antiquities and Parks: A tile of Breathtaking Appeal pays +2 Science beside a Mountain or a Natural Wonder, and +2 Culture beside Woods or a Wonder. Every tile of a city with a National Park has +1 Appeal.",
    ),
    other(
        "America",
        "LEADER_T_ROOSEVELT_ROUGHRIDER",
        "Teddy Roosevelt (Rough Rider)",
        "Roosevelt Corollary: Units have +5 Combat Strength on the Capital's continent. An Envoy counts twice at a city-state joined to America by a Trade Route. The Rough Rider replaces the Cuirassier.",
    ),
    first("Arabia", "LEADER_SALADIN", "Saladin"),
    other(
        "Arabia",
        "LEADER_SALADIN_ALT",
        "Saladin (Sultan)",
        "The Victorious: Flanking and Support count twice for every unit, religious ones too.",
    ),
    first("Australia", "LEADER_JOHN_CURTIN", "John Curtin"),
    first("Aztec", "LEADER_MONTEZUMA", "Montezuma"),
    first("Babylon", "LEADER_HAMMURABI", "Hammurabi"),
    first("Brazil", "LEADER_PEDRO", "Pedro II"),
    first("Byzantium", "LEADER_BASIL", "Basil II"),
    other(
        "Byzantium",
        "LEADER_THEODORA",
        "Theodora",
        "Metanoia: A Holy Site pays its adjacency bonus in Culture as well. Farms give Holy Sites and Hippodromes an adjacency bonus of Faith.",
    ),
    first("Canada", "LEADER_LAURIER", "Wilfrid Laurier"),
    first("China", "LEADER_QIN", "Qin Shi Huang"),
    other(
        "China",
        "LEADER_KUBLAI_KHAN_CHINA",
        "Kublai Khan (China)",
        "Gerege: One more Economic policy slot in every government. The first Trading Post in each civilization brings a random Eureka and a random Inspiration.",
    ),
    other(
        "China",
        "LEADER_QIN_ALT",
        "Qin (Unifier)",
        "Thirty-Six Stratagems: A melee unit can turn the Barbarians beside it to China's side, and is used up by it.",
    ),
    other(
        "China",
        "LEADER_WU_ZETIAN",
        "Wu Zetian",
        "Manual of Entrapment: Spies abroad work one level better, and a mission that succeeds brings the city's Science, Culture and Faith of that turn. Defensive Tactics brings a Spy, and room for one more. Cities sell Spies for Faith.",
    ),
    other(
        "China",
        "LEADER_YONGLE",
        "Yongle",
        "Lijia: A city can turn half its Production into Food or Faith, or all of it into Gold. A city of 10 or more Citizens makes +2 Gold, +1 Science and +1 Culture for each of them.",
    ),
    first("Cree", "LEADER_POUNDMAKER", "Poundmaker"),
    first("Egypt", "LEADER_CLEOPATRA", "Cleopatra"),
    other(
        "Egypt",
        "LEADER_CLEOPATRA_ALT",
        "Cleopatra (Ptolemaic)",
        "Arrival of Hapi: A resource on Floodplains pays +1 Food and +1 Culture. Floodplains add 1 Appeal to the tiles beside them instead of taking 1.",
    ),
    other(
        "Egypt",
        "LEADER_RAMSES",
        "Ramses II",
        "Abu Simbel: A finished building brings 15% of its cost as Culture, and a Wonder 30%.",
    ),
    first("England", "LEADER_VICTORIA", "Victoria"),
    other(
        "England",
        "LEADER_ELEANOR_ENGLAND",
        "Eleanor of Aquitaine (England)",
        "Court of Love: Each of England's Great Works takes 1 Loyalty a turn from every foreign city near it. A city that leaves another civilization under England's pressure joins England at once.",
    ),
    other(
        "England",
        "LEADER_ELIZABETH",
        "Elizabeth I",
        "Drake's Legacy: The first Great Admiral brings room for 2 more Trade Routes. A route to a city-state earns +3 Gold for each specialty district where it starts. Naval units plunder twice as much from a Trade Route.",
    ),
    other(
        "England",
        "LEADER_VICTORIA_ALT",
        "Victoria (Age of Steam)",
        "Age of Steam: +10% Production in a city for each building of its Industrial Zone. A strategic resource pays +2 Production.",
    ),
    first("Ethiopia", "LEADER_MENELIK", "Menelik II"),
    first("France", "LEADER_CATHERINE_DE_MEDICI", "Catherine de Medici"),
    other(
        "France",
        "LEADER_CATHERINE_DE_MEDICI_ALT",
        "Catherine de Medici (Magnificence)",
        "Catherine's Magnificences: An improved luxury beside a Theater Square or a Château pays +2 Culture. A city with a Theater Square can hold a Court Festival.",
    ),
    other(
        "France",
        "LEADER_ELEANOR_FRANCE",
        "Eleanor of Aquitaine (France)",
        "Court of Love: Each of France's Great Works takes 1 Loyalty a turn from every foreign city near it. A city that leaves another civilization under France's pressure joins France at once.",
    ),
    first("Gaul", "LEADER_AMBIORIX", "Ambiorix"),
    first("Georgia", "LEADER_TAMAR", "Tamar"),
    first("Germany", "LEADER_BARBAROSSA", "Frederick Barbarossa"),
    other(
        "Germany",
        "LEADER_LUDWIG",
        "Ludwig II",
        "Swan King: A Wonder, finished or not, pays +2 Culture for each district beside it. With Castles, the Culture that districts and Wonders have from adjacency pays as much Tourism.",
    ),
    first("Gran Colombia", "LEADER_SIMON_BOLIVAR", "Simón Bolívar"),
    first("Greece", "LEADER_PERICLES", "Pericles"),
    other(
        "Greece",
        "LEADER_GORGO",
        "Gorgo",
        "Thermopylae: A kill brings Culture worth half the loser's Combat Strength. Units have +1 Combat Strength for each Military policy card in use.",
    ),
    first("Hungary", "LEADER_MATTHIAS_CORVINUS", "Matthias Corvinus"),
    first("Inca", "LEADER_PACHACUTI", "Pachacuti"),
    first("India", "LEADER_GANDHI", "Gandhi"),
    other(
        "India",
        "LEADER_CHANDRAGUPTA",
        "Chandragupta",
        "Arthashastra: Military Training allows a War of Territorial Expansion. For 10 turns after declaring one, units have +2 Movement and +5 Combat Strength.",
    ),
    first("Indonesia", "LEADER_GITARJA", "Gitarja"),
    first("Japan", "LEADER_HOJO", "Hojo Tokimune"),
    other(
        "Japan",
        "LEADER_TOKUGAWA",
        "Tokugawa",
        "Bakuhan: A Trade Route between Japan's cities earns +2 Gold, +1 Science and +1 Culture for each specialty district at its end, and one to another civilization a quarter less of everything. Cities within 6 tiles of the Capital stay loyal. With Flight, each of their districts pays +1 Tourism.",
    ),
    first("Khmer", "LEADER_JAYAVARMAN", "Jayavarman VII"),
    first("Kongo", "LEADER_MVEMBA", "Mvemba a Nzinga"),
    other(
        "Kongo",
        "LEADER_NZINGA_MBANDE",
        "Nzinga Mbande",
        "Queen of Ndongo and Matamba: Cities on the Capital's continent make 10% more of every yield, and those on another 15% less.",
    ),
    first("Korea", "LEADER_SEONDEOK", "Seondeok"),
    other(
        "Korea",
        "LEADER_SEJONG",
        "Sejong",
        "Hangul: The first technology of each new era brings two turns' worth of Science as Culture.",
    ),
    first("Macedon", "LEADER_ALEXANDER", "Alexander"),
    first("Mali", "LEADER_MANSA_MUSA", "Mansa Musa"),
    other(
        "Mali",
        "LEADER_SUNDIATA_KEITA",
        "Sundiata Keita",
        "Sogolon: Great People cost 20% less Gold. A Market holds 2 Great Works of Writing, and each such work pays +4 Gold and +2 Production.",
    ),
    first("Maori", "LEADER_KUPE", "Kupe"),
    first("Mapuche", "LEADER_LAUTARO", "Lautaro"),
    first("Maya", "LEADER_LADY_SIX_SKY", "Lady Six Sky"),
    first("Mongolia", "LEADER_GENGHIS_KHAN", "Genghis Khan"),
    other(
        "Mongolia",
        "LEADER_KUBLAI_KHAN_MONGOLIA",
        "Kublai Khan (Mongolia)",
        "Gerege: One more Economic policy slot in every government. The first Trading Post in each civilization brings a random Eureka and a random Inspiration.",
    ),
    first("Netherlands", "LEADER_WILHELMINA", "Wilhelmina"),
    first("Norway", "LEADER_HARDRADA", "Harald Hardrada"),
    other(
        "Norway",
        "LEADER_HARALD_ALT",
        "Harald Hardrada (Varangian)",
        "Varangian Guard: Units cost 2 Gold less a turn, and a levy a quarter of its price. A levied unit's kill brings Science, Culture and Faith, each worth half the loser's Combat Strength. A Stave Church earns +1 Influence a turn.",
    ),
    first("Nubia", "LEADER_AMANITORE", "Amanitore"),
    first("Ottomans", "LEADER_SULEIMAN", "Suleiman"),
    other(
        "Ottomans",
        "LEADER_SULEIMAN_ALT",
        "Suleiman (Muhteşem)",
        "The Magnificent: +15% Science and Culture in a Golden Age. Outside one, +4 Combat Strength against a civilization that is not in one either.",
    ),
    first("Persia", "LEADER_CYRUS", "Cyrus"),
    other(
        "Persia",
        "LEADER_NADER_SHAH",
        "Nader Shah",
        "Sword of Persia: +5 Combat Strength when attacking an unhurt unit. A Trade Route between Persia's cities earns +3 Gold and +2 Faith if somebody else founded the city it starts from.",
    ),
    first("Phoenicia", "LEADER_DIDO", "Dido"),
    first("Poland", "LEADER_JADWIGA", "Jadwiga"),
    first("Portugal", "LEADER_JOAO_III", "João III"),
    first("Rome", "LEADER_TRAJAN", "Trajan"),
    other(
        "Rome",
        "LEADER_JULIUS_CAESAR",
        "Julius Caesar",
        "Veni, Vidi, Vici: Taking a city for the first time or clearing a Barbarian camp brings 300 Gold, 500 with Metal Casting and 700 with Steel. Against Barbarians units have +5 Combat Strength and always learn.",
    ),
    first("Russia", "LEADER_PETER_GREAT", "Peter"),
    first("Scotland", "LEADER_ROBERT_THE_BRUCE", "Robert the Bruce"),
    first("Scythia", "LEADER_TOMYRIS", "Tomyris"),
    first("Spain", "LEADER_PHILIP_II", "Philip II"),
    first("Sumeria", "LEADER_GILGAMESH", "Gilgamesh"),
    first("Sweden", "LEADER_KRISTINA", "Kristina"),
    first("Vietnam", "LEADER_LADY_TRIEU", "Ba Trieu"),
    first("Zulu", "LEADER_SHAKA", "Shaka"),
];

/// What a leader is called elsewhere in the game, where that is not `name`.
const ALSO_CALLED: [(&str, &str); 9] = [
    (
        "LEADER_CATHERINE_DE_MEDICI",
        "Catherine de Medici (Black Queen)",
    ),
    ("LEADER_CLEOPATRA", "Cleopatra (Egyptian)"),
    ("LEADER_HARDRADA", "Harald Hardrada (Konge)"),
    ("LEADER_LADY_TRIEU", "Bà Triệu"),
    ("LEADER_QIN", "Qin (Mandate of Heaven)"),
    ("LEADER_SALADIN", "Saladin (Vizier)"),
    ("LEADER_SULEIMAN", "Suleiman (Kanuni)"),
    ("LEADER_T_ROOSEVELT", "Teddy Roosevelt (Bull Moose)"),
    ("LEADER_VICTORIA", "Victoria (Age of Empire)"),
];

/// A host can also name an Expanded leader. The regular game's picker and
/// free-text lookup keep the stock catalog.
pub fn of_type(host: &str) -> Option<&'static Leader> {
    LEADERS
        .iter()
        .find(|leader| leader.host == host)
        .or_else(|| crate::premier::expanded::entry(host).map(|row| &row.leader))
}

/// The leader somebody asked for, by name (`Ramses II`) or by host type, with or
/// without its `LEADER_` (`ramses`). Capitals do not matter.
pub fn find(asked: &str) -> Option<&'static Leader> {
    let asked = asked.trim();
    let mut others = ALSO_CALLED.iter();
    let other = others.find(|(_, name)| name.eq_ignore_ascii_case(asked));
    let asked = other.map_or(asked, |(host, _)| *host);
    LEADERS.iter().find(|leader| {
        let short = leader.host.trim_start_matches("LEADER_");
        [leader.name, leader.host, short]
            .iter()
            .any(|known| known.eq_ignore_ascii_case(asked))
    })
}

/// Whether a seat of a game with this pool can be `asked`: a civilization, or one
/// of its leaders.
pub fn offered_in(asked: &str, pool: LeaderPool) -> bool {
    let civ = find(asked).map_or(asked, |leader| leader.civ);
    leader_roster::entry(civ).is_some_and(|entry| entry.available && entry.pool == pool)
}

/// The first city of a leader who does not open with the first name on the
/// civilization's list, `CapitalName` of the shipped rows. Seoul and Tokyo are
/// Hanseong and Edo there, as in those leaders' own time.
pub fn capital_of(host: &str) -> Option<&'static str> {
    Some(match host {
        "LEADER_GORGO" => "Sparta",
        "LEADER_KUBLAI_KHAN_CHINA" | "LEADER_YONGLE" => "Beijing",
        "LEADER_KUBLAI_KHAN_MONGOLIA" => "Xanadu",
        "LEADER_LUDWIG" => "Munich",
        "LEADER_NADER_SHAH" => "Mashhad",
        "LEADER_NZINGA_MBANDE" => "Kabasa",
        "LEADER_SEJONG" => "Hanseong",
        "LEADER_TOKUGAWA" => "Edo",
        "LEADER_WU_ZETIAN" => "Shendu",
        _ => crate::premier::expanded::entry(host)?.capital,
    })
}

/// Those who play `civ`, or any civilization, only where they are named.
pub fn others(civ: Option<&str>) -> impl Iterator<Item = &'static Leader> + '_ {
    let named = LEADERS.iter().filter(|leader| !leader.note.is_empty());
    named.filter(move |leader| civ.is_none_or(|civ| leader.civ == civ))
}

/// The leader who plays `civ` when nobody is named.
pub fn who_plays(civ: &str) -> Option<&'static Leader> {
    LEADERS.iter().find(|leader| leader.civ == civ)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::Rules;

    #[test]
    fn the_first_leader_of_each_civilization_is_the_one_the_rules_name() {
        let rules = Rules::shipped();
        for leader in &LEADERS {
            assert!(rules.civs.contains_key(leader.civ), "{leader:?}");
            let first = who_plays(leader.civ).unwrap();
            assert_eq!(first.name, rules.civs[leader.civ].leader, "{leader:?}");
            assert_eq!(first == leader, leader.note.is_empty(), "{leader:?}");
        }
        assert_eq!(others(None).count(), 27);
        assert_eq!(others(Some("China")).count(), 4);
        for leader in others(None) {
            let (name, does) = leader.note.split_once(": ").unwrap();
            assert!(name.len() < 40 && does.ends_with('.'), "{leader:?}");
            assert!(
                !leader.note.contains('\n') && does.len() < 480,
                "{leader:?}"
            );
        }
        for entry in LeaderPool::Civ6.entries() {
            assert!(who_plays(&entry.civ).is_some(), "{}", entry.civ);
        }
    }

    /// The game's own list has the same 77, and each of its names finds its leader.
    #[test]
    fn the_games_own_list_of_leaders_is_this_one() {
        let shipped = include_str!("../../../data/civ6_leader_picker_labels.json");
        let shipped: serde_json::Value = serde_json::from_str(shipped).unwrap();
        let shipped = shipped["leaders"].as_object().unwrap();
        assert_eq!(shipped.len(), LEADERS.len());
        for (host, row) in shipped {
            let leader = of_type(host).unwrap();
            let civ = row["civilization_name"].as_str().unwrap();
            assert_eq!(leader.civ, civ.replace('ā', "a"));
            assert_eq!(find(row["label"].as_str().unwrap()), Some(leader), "{host}");
        }
    }

    #[test]
    fn a_leader_is_found_by_name_or_type_and_no_civilization_is_one() {
        for leader in &LEADERS {
            assert_eq!(find(leader.name), Some(leader));
            assert_eq!(find(leader.host), Some(leader));
            assert_eq!(of_type(leader.host), Some(leader));
            assert_eq!(find(leader.civ), None, "{leader:?}");
        }
        assert_eq!(find(" ramses ").unwrap().civ, "Egypt");
        assert_eq!(find("somebody else"), None);
        let historical = LeaderPool::ExpandedHistorical;
        for (asked, civ6, other) in [
            ("Egypt", true, false),
            ("Ramses II", true, false),
            ("Denmark", false, true),
            ("Atlantis", false, false),
        ] {
            assert_eq!(offered_in(asked, LeaderPool::Civ6), civ6, "{asked}");
            assert_eq!(offered_in(asked, historical), other, "{asked}");
        }
    }
}
