//! Great Person points a pantheon pays for a district or a building: Divine Spark,
//! and the league's God of War (`BBG_WAR_AND_PLUNDER_*`). Before Gathering Storm
//! Divine Spark asked for no Library and no Amphitheater.

use super::*;

/// One shipped row: 1 point of a class for each city that holds the district and,
/// where the row names buildings, one of them.
pub(super) struct PantheonPoints {
    effect: Name,
    pub(super) district: Name,
    pub(super) buildings: &'static [&'static str],
    /// As `gp_kind_slot` numbers the classes.
    pub(super) slot: usize,
}

const ROWS: [(&str, &str, &[&str], &str); 13] = [
    ("library_gpp", "campus", &["library"], "scientist"),
    ("campus_gpp", "campus", &[], "scientist"),
    ("holy_site_gpp", "holy_site", &[], "prophet"),
    ("theater_square_gpp", "theater_square", &[], "writer"),
    ("district_gpp", "holy_site", &[], "prophet"),
    (
        "district_gpp",
        "theater_square",
        &["amphitheater"],
        "writer",
    ),
    ("workshop_gpp", "industrial_zone", &["workshop"], "engineer"),
    (
        "war_building_gpp",
        "encampment",
        &["barracks", "stable"],
        "general",
    ),
    (
        "war_building_gpp",
        "encampment",
        &["military_academy"],
        "general",
    ),
    ("war_building_gpp", "harbor", &["lighthouse"], "admiral"),
    ("war_building_gpp", "harbor", &["seaport"], "admiral"),
    (
        "war_building_gpp",
        "commercial_hub",
        &["market"],
        "merchant",
    ),
    (
        "war_building_gpp",
        "commercial_hub",
        &["stock_exchange"],
        "merchant",
    ),
];

fn rows() -> &'static [PantheonPoints; 13] {
    static TABLE: std::sync::OnceLock<[PantheonPoints; 13]> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        ROWS.map(|(effect, district, buildings, class)| PantheonPoints {
            effect: Name::new(effect),
            district: Name::new(district),
            buildings,
            slot: gp_kind_slot(class).expect("a Great Person class"),
        })
    })
}

impl Game {
    /// The rows `pid`'s pantheon pays, each with its points.
    pub(super) fn pantheon_great_people(
        &self,
        pid: usize,
    ) -> impl Iterator<Item = (&'static PantheonPoints, f64)> + '_ {
        let effects = self.player_pantheon_spec(pid).map(|belief| &belief.effects);
        effects
            .filter(|effects| !effects.is_empty())
            .into_iter()
            .flat_map(|effects| {
                rows()
                    .iter()
                    .map(|row| (row, effects.get_name(row.effect).unwrap_or(0.0)))
            })
            .filter(|&(_, points)| points > 0.0)
    }
}
