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

/// One leader.
#[derive(Debug, PartialEq, Eq)]
pub struct Leader {
    /// The civilization's name in `data/civs.json`.
    pub civ: &'static str,
    /// The type of the shipped tables, which the rules for one leader ask for.
    pub host: &'static str,
    /// What the game calls the leader.
    pub name: &'static str,
}

const fn leader(civ: &'static str, host: &'static str, name: &'static str) -> Leader {
    Leader { civ, host, name }
}

/// Every leader, by civilization. The first of each is the one who plays it when
/// nobody is named.
pub const LEADERS: [Leader; 77] = [
    leader("America", "LEADER_ABRAHAM_LINCOLN", "Abraham Lincoln"),
    leader(
        "America",
        "LEADER_T_ROOSEVELT",
        "Teddy Roosevelt (Bull Moose)",
    ),
    leader(
        "America",
        "LEADER_T_ROOSEVELT_ROUGHRIDER",
        "Teddy Roosevelt (Rough Rider)",
    ),
    leader("Arabia", "LEADER_SALADIN", "Saladin"),
    leader("Arabia", "LEADER_SALADIN_ALT", "Saladin (Sultan)"),
    leader("Australia", "LEADER_JOHN_CURTIN", "John Curtin"),
    leader("Aztec", "LEADER_MONTEZUMA", "Montezuma"),
    leader("Babylon", "LEADER_HAMMURABI", "Hammurabi"),
    leader("Brazil", "LEADER_PEDRO", "Pedro II"),
    leader("Byzantium", "LEADER_BASIL", "Basil II"),
    leader("Byzantium", "LEADER_THEODORA", "Theodora"),
    leader("Canada", "LEADER_LAURIER", "Wilfrid Laurier"),
    leader("China", "LEADER_QIN", "Qin Shi Huang"),
    leader("China", "LEADER_KUBLAI_KHAN_CHINA", "Kublai Khan (China)"),
    leader("China", "LEADER_QIN_ALT", "Qin (Unifier)"),
    leader("China", "LEADER_WU_ZETIAN", "Wu Zetian"),
    leader("China", "LEADER_YONGLE", "Yongle"),
    leader("Cree", "LEADER_POUNDMAKER", "Poundmaker"),
    leader("Egypt", "LEADER_CLEOPATRA", "Cleopatra"),
    leader("Egypt", "LEADER_CLEOPATRA_ALT", "Cleopatra (Ptolemaic)"),
    leader("Egypt", "LEADER_RAMSES", "Ramses II"),
    leader("England", "LEADER_VICTORIA", "Victoria"),
    leader(
        "England",
        "LEADER_ELEANOR_ENGLAND",
        "Eleanor of Aquitaine (England)",
    ),
    leader("England", "LEADER_ELIZABETH", "Elizabeth I"),
    leader("England", "LEADER_VICTORIA_ALT", "Victoria (Age of Steam)"),
    leader("Ethiopia", "LEADER_MENELIK", "Menelik II"),
    leader(
        "France",
        "LEADER_CATHERINE_DE_MEDICI",
        "Catherine de Medici",
    ),
    leader(
        "France",
        "LEADER_CATHERINE_DE_MEDICI_ALT",
        "Catherine de Medici (Magnificence)",
    ),
    leader(
        "France",
        "LEADER_ELEANOR_FRANCE",
        "Eleanor of Aquitaine (France)",
    ),
    leader("Gaul", "LEADER_AMBIORIX", "Ambiorix"),
    leader("Georgia", "LEADER_TAMAR", "Tamar"),
    leader("Germany", "LEADER_BARBAROSSA", "Frederick Barbarossa"),
    leader("Germany", "LEADER_LUDWIG", "Ludwig II"),
    leader("Gran Colombia", "LEADER_SIMON_BOLIVAR", "Simón Bolívar"),
    leader("Greece", "LEADER_PERICLES", "Pericles"),
    leader("Greece", "LEADER_GORGO", "Gorgo"),
    leader("Hungary", "LEADER_MATTHIAS_CORVINUS", "Matthias Corvinus"),
    leader("Inca", "LEADER_PACHACUTI", "Pachacuti"),
    leader("India", "LEADER_GANDHI", "Gandhi"),
    leader("India", "LEADER_CHANDRAGUPTA", "Chandragupta"),
    leader("Indonesia", "LEADER_GITARJA", "Gitarja"),
    leader("Japan", "LEADER_HOJO", "Hojo Tokimune"),
    leader("Japan", "LEADER_TOKUGAWA", "Tokugawa"),
    leader("Khmer", "LEADER_JAYAVARMAN", "Jayavarman VII"),
    leader("Kongo", "LEADER_MVEMBA", "Mvemba a Nzinga"),
    leader("Kongo", "LEADER_NZINGA_MBANDE", "Nzinga Mbande"),
    leader("Korea", "LEADER_SEONDEOK", "Seondeok"),
    leader("Korea", "LEADER_SEJONG", "Sejong"),
    leader("Macedon", "LEADER_ALEXANDER", "Alexander"),
    leader("Mali", "LEADER_MANSA_MUSA", "Mansa Musa"),
    leader("Mali", "LEADER_SUNDIATA_KEITA", "Sundiata Keita"),
    leader("Maori", "LEADER_KUPE", "Kupe"),
    leader("Mapuche", "LEADER_LAUTARO", "Lautaro"),
    leader("Maya", "LEADER_LADY_SIX_SKY", "Lady Six Sky"),
    leader("Mongolia", "LEADER_GENGHIS_KHAN", "Genghis Khan"),
    leader(
        "Mongolia",
        "LEADER_KUBLAI_KHAN_MONGOLIA",
        "Kublai Khan (Mongolia)",
    ),
    leader("Netherlands", "LEADER_WILHELMINA", "Wilhelmina"),
    leader("Norway", "LEADER_HARDRADA", "Harald Hardrada"),
    leader("Norway", "LEADER_HARALD_ALT", "Harald Hardrada (Varangian)"),
    leader("Nubia", "LEADER_AMANITORE", "Amanitore"),
    leader("Ottomans", "LEADER_SULEIMAN", "Suleiman"),
    leader("Ottomans", "LEADER_SULEIMAN_ALT", "Suleiman (Muhteşem)"),
    leader("Persia", "LEADER_CYRUS", "Cyrus"),
    leader("Persia", "LEADER_NADER_SHAH", "Nader Shah"),
    leader("Phoenicia", "LEADER_DIDO", "Dido"),
    leader("Poland", "LEADER_JADWIGA", "Jadwiga"),
    leader("Portugal", "LEADER_JOAO_III", "João III"),
    leader("Rome", "LEADER_TRAJAN", "Trajan"),
    leader("Rome", "LEADER_JULIUS_CAESAR", "Julius Caesar"),
    leader("Russia", "LEADER_PETER_GREAT", "Peter"),
    leader("Scotland", "LEADER_ROBERT_THE_BRUCE", "Robert the Bruce"),
    leader("Scythia", "LEADER_TOMYRIS", "Tomyris"),
    leader("Spain", "LEADER_PHILIP_II", "Philip II"),
    leader("Sumeria", "LEADER_GILGAMESH", "Gilgamesh"),
    leader("Sweden", "LEADER_KRISTINA", "Kristina"),
    leader("Vietnam", "LEADER_LADY_TRIEU", "Ba Trieu"),
    leader("Zulu", "LEADER_SHAKA", "Shaka"),
];

/// What a leader is called elsewhere in the game, where that is not `name`.
const ALSO_CALLED: [(&str, &str); 8] = [
    ("LEADER_CLEOPATRA", "Cleopatra (Egyptian)"),
    ("LEADER_HARDRADA", "Harald Hardrada (Konge)"),
    ("LEADER_LADY_TRIEU", "Bà Triệu"),
    ("LEADER_QIN", "Qin (Mandate of Heaven)"),
    ("LEADER_SALADIN", "Saladin (Vizier)"),
    ("LEADER_SULEIMAN", "Suleiman (Kanuni)"),
    ("LEADER_T_ROOSEVELT", "Teddy Roosevelt"),
    ("LEADER_VICTORIA", "Victoria (Age of Empire)"),
];

/// The leader with this host type.
pub fn of_type(host: &str) -> Option<&'static Leader> {
    LEADERS.iter().find(|leader| leader.host == host)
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
        _ => return None,
    })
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
