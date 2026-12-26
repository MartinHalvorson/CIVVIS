//! ⭐ The unit ledger on the screen's row, and its on−off read beside the city
//! ledger (2026-11-12).
//!
//! Each row carries the seat's `CombatLedger` (`game/combat_ledger.rs`):
//! enemy military units it killed, its own military units lost — split by
//! who struck, a major, a city-state or the barbarians — and its own
//! civilians and support units captured or destroyed; and, from the agent's
//! census (`ai/advanced/last_orders.rs`), which step last ordered each of its
//! military units that died. `--analyze` prints the on−off Δ of the ledger
//! beside `cities_taken` and `cities_lost`, so a gene that moves the exchange
//! can be told from one that only moves the game.

#[allow(unused_imports)]
use civvis::chipcheck::ChipCmp as _;
use super::{pace_abs_z, pace_cell, pace_json, GeneEstimate, Row};
use civvis::game::Game;

/// How a column is read off one row.
type Read = fn(&Row) -> Option<f64>;

/// The columns the read sets side by side: the cities a seat held at two
/// marks, the city ledger the rows already carried, then the unit ledger.
/// Each is `None` on a row written before it existed.
///
/// ⭐ Why the cities held (2026-12-23). Nine cities by turn 100 is the lead
/// that goes with the most wins at Deity (Civ Analytics, +15 points), and no
/// report said which genes give a seat more cities, so whether adding them
/// wins could not be asked of a screen. `cities_150` is read at turn 99 of an
/// Online game, the moment that lead is.
///
/// ⭐ And what they built (2026-12-24). Twelve districts by turn 100 goes with
/// more Deity wins still (+17 points, +13 among games of as many cities), and
/// at the same number of cities the games that held more made 96 Production a
/// turn where the rest made 73. `districts_150` and `production_150` say which
/// genes give a seat either, at the same moment ([`built`]).
pub(super) const COLUMNS: [(&str, Read); 12] = [
    ("cities_60", |row| row.cities_60.map(|n| n as f64)),
    ("cities_150", |row| row.cities_150.map(|n| n as f64)),
    ("districts_150", |row| row.districts_150.map(|n| n as f64)),
    ("production_150", |row| row.production_150),
    ("cities_taken", |row| row.cities_taken.map(|n| n as f64)),
    ("cities_lost", |row| row.cities_lost.map(|n| n as f64)),
    // Its own cities that revolted to the Free Cities on Loyalty (#7005):
    // about 80% of the city losses in the first batch that carried it.
    ("loyalty_revolts", |row| {
        row.loyalty_revolts.map(|n| n as f64)
    }),
    ("units_killed", |row| row.units_killed.map(f64::from)),
    ("units_lost", |row| row.units_lost.map(f64::from)),
    ("units_lost_to_majors", |row| {
        row.units_lost_to_majors.map(f64::from)
    }),
    ("units_lost_to_barbarians", |row| {
        row.units_lost_to_barbarians.map(f64::from)
    }),
    ("civilians_lost", |row| row.civilians_lost.map(f64::from)),
];

/// The districts a seat's cities have finished and the Production they make a
/// turn, as the live ladder's marks count them: City Centers and wonders are
/// in neither count.
pub(super) fn built(g: &Game, pid: usize) -> (usize, f64) {
    let _memo = g.query_memo();
    let cities = g.player_city_ids(pid);
    let districts = cities
        .iter()
        .filter_map(|id| g.cities.get(id))
        .map(|city| city.districts.len())
        .sum();
    let production = cities.iter().map(|id| g.city_yields(*id).production).sum();
    (districts, production)
}

/// Each column's outcome over the screened rows, `Some` only when every row
/// carries it: a file written before the ledger reads as no measurement,
/// never as a Δ of zero.
pub(super) fn outcomes(rows: &[&Row]) -> Vec<Option<Vec<f64>>> {
    COLUMNS
        .iter()
        .map(|(_, read)| {
            rows.iter()
                .map(|row| read(row))
                .collect::<Option<Vec<f64>>>()
                .filter(|values| !values.is_empty())
        })
        .collect()
}

/// The table, only when the rows carry the unit ledger.
pub(super) fn print(genes: &[GeneEstimate]) {
    let units = COLUMNS
        .iter()
        .position(|(name, _)| *name == "units_lost")
        .expect("a units_lost column");
    if !genes
        .iter()
        .any(|e| e.unit_ledger.get(units).copied().flatten().is_some())
    {
        return;
    }
    let mut by_losses: Vec<&GeneEstimate> = genes.iter().collect();
    by_losses.sort_by(|a, b| {
        pace_abs_z(b.unit_ledger[units]).chip_cmp(&pace_abs_z(a.unit_ledger[units]))
    });
    let cell = |e: &GeneEstimate, name: &str| {
        let column = COLUMNS
            .iter()
            .position(|(column, _)| *column == name)
            .expect("a ledger column");
        pace_cell(e.unit_ledger[column])
    };
    println!(
        "\n{:<28} {:>14} {:>7}  {:>14} {:>7}  {:>14} {:>7}  {:>14} {:>7}  {:>14} {:>7}",
        "unit ledger",
        "cities takenΔ",
        "z",
        "cities lostΔ",
        "z",
        "revoltsΔ",
        "z",
        "units killedΔ",
        "z",
        "units lostΔ",
        "z"
    );
    for e in &by_losses {
        println!(
            "{:<28} {}  {}  {}  {}  {}",
            e.tag,
            cell(e, "cities_taken"),
            cell(e, "cities_lost"),
            cell(e, "loyalty_revolts"),
            cell(e, "units_killed"),
            cell(e, "units_lost"),
        );
    }
    println!(
        "\n{:<28} {:>14} {:>7}  {:>14} {:>7}  {:>14} {:>7}",
        "unit losses by who", "to majorsΔ", "z", "to barbariansΔ", "z", "civilians lostΔ", "z"
    );
    for e in &by_losses {
        println!(
            "{:<28} {}  {}  {}",
            e.tag,
            cell(e, "units_lost_to_majors"),
            cell(e, "units_lost_to_barbarians"),
            cell(e, "civilians_lost"),
        );
    }
    println!(
        "\n{:<28} {:>14} {:>7}  {:>14} {:>7}  {:>14} {:>7}  {:>14} {:>7}",
        "cities held, and what they built",
        "cities@60Δ",
        "z",
        "cities@150Δ",
        "z",
        "districts@150Δ",
        "z",
        "Prod.@150Δ",
        "z"
    );
    let held = COLUMNS
        .iter()
        .position(|(name, _)| *name == "cities_150")
        .expect("a cities_150 column");
    let mut by_cities: Vec<&GeneEstimate> = genes.iter().collect();
    by_cities.sort_by(|a, b| {
        pace_abs_z(b.unit_ledger[held]).chip_cmp(&pace_abs_z(a.unit_ledger[held]))
    });
    for e in &by_cities {
        println!(
            "{:<28} {}  {}  {}  {}",
            e.tag,
            cell(e, "cities_60"),
            cell(e, "cities_150"),
            cell(e, "districts_150"),
            cell(e, "production_150"),
        );
    }
    println!(
        "unit ledger cells are seats-on minus seats-off in cities or units per game ± one \
         clustered standard error, then z; revolts are the seat's own cities lost to Loyalty \
         (`loyalty_revolts`); a unit is counted where the engine removes it in \
         combat (`game/combat_ledger.rs`), civilians and support units apart"
    );
}

/// The ledger's contrasts as the analysis JSON carries them: one object per
/// column, `null` where the rows predate it.
pub(super) fn json(e: &GeneEstimate) -> serde_json::Value {
    COLUMNS
        .iter()
        .zip(&e.unit_ledger)
        .map(|((name, _), estimate)| (name.to_string(), pace_json(*estimate, e.n_on, e.n_off)))
        .collect::<serde_json::Map<String, serde_json::Value>>()
        .into()
}
