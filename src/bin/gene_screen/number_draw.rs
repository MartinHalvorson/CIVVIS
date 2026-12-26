//! `--number-draw P` and `--numbers NAME=VALUE,...`: play the measured seats on
//! other strategy numbers than the shipped ones.
//!
//! Every gene of the screen is a switch. Beneath them the agent reads the
//! numbers of [`Weights`] (soldiers per city, when to stop settling, what each
//! kind of build is worth), which every shipped seat plays at
//! `Weights::default()`. With `--number-draw` each measured seat draws each
//! number low or high with half of P each and keeps the shipped value
//! otherwise, so one batch prices them all, as `--p-on` does for genes.
//! `--numbers` gives every measured seat the named values, for a paired check
//! of what a draw suggested. The values that are not the shipped ones are on
//! the seat's row, as `numbers`. Rival chairs and field seats keep theirs.

use super::options::refuse;
use super::*;
use civvis::ai::Weights;

/// A number of the genome, and the low and high value a draw gives it.
struct Number {
    name: &'static str,
    low: f64,
    high: f64,
}

const fn number(name: &'static str, low: f64, high: f64) -> Number {
    Number { name, low, high }
}

/// Every number a seat of the major agent can read, at about two thirds and
/// one and a half times what it ships as. The opening book's four picks are
/// left out: they are places in a menu, not amounts.
const NUMBERS: &[Number] = &[
    number("city_target", 3.0, 6.0),
    number("settler_min_pop", 1.0, 3.0),
    number("settler_stop_turn", 100.0, 225.0),
    number("mil_per_city", 0.6, 1.6),
    number("builder_per_city", 0.3, 0.8),
    number("war_ratio", 1.2, 2.7),
    number("war_margin", 0.0, 40.0),
    number("peace_ratio", 0.4, 0.9),
    number("war_min_turn", 25.0, 65.0),
    number("attack_floor", -8.0, 8.0),
    number("kill_bonus", 15.0, 40.0),
    number("trade_caution", 0.65, 1.5),
    number("settle_food", 0.8, 1.8),
    number("settle_prod", 0.65, 1.5),
    number("settle_gold", 0.2, 0.45),
    number("settle_dist", 0.25, 0.65),
    number("min_city_dist", 3.0, 5.0),
    number("wonder_min_bld", 2.0, 5.0),
    number("faith_builder", 80.0, 180.0),
    number("d_campus", 2.6, 6.0),
    number("d_commercial", 2.0, 4.5),
    number("d_holy", 1.3, 3.0),
    number("d_theater", 0.65, 1.5),
    number("mv_support", 1.3, 3.0),
    number("mv_threat", 0.3, 0.8),
    number("command_radius", 4.0, 9.0),
    number("muster_radius", 2.0, 5.0),
    number("muster_readiness", 0.45, 0.9),
    number("cohesion", 2.0, 4.5),
    number("focus_fire", 1.6, 3.8),
    number("screen", 2.6, 6.0),
    number("role_spacing", 1.3, 3.0),
    number("objective_progress", 1.6, 3.8),
    number("local_superiority", 4.0, 9.0),
    number("withdraw_hp", 32.0, 58.0),
    number("rejoin_hp", 68.0, 92.0),
    number("p_military", 0.65, 1.5),
    number("p_builder", 0.65, 1.5),
    number("p_trader", 0.65, 1.5),
    number("p_building", 0.65, 1.5),
    number("p_district", 0.65, 1.5),
    number("p_wonder", 0.65, 1.5),
    number("p_project", 0.65, 1.5),
    number("pol_food", 0.4, 0.9),
    number("pol_production", 0.65, 1.5),
    number("pol_gold", 0.4, 0.9),
    number("pol_science", 0.65, 1.5),
    number("pol_culture", 0.65, 1.5),
    number("pol_faith", 0.45, 1.05),
    number("pol_military", 0.03, 0.08),
    number("pol_swap_margin", 0.1, 0.23),
];

static DRAW: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
static GIVEN: std::sync::OnceLock<BTreeMap<String, f64>> = std::sync::OnceLock::new();

/// Read both flags once for the process.
pub(super) fn from_args(args: &[String]) {
    if let Some(spec) = text(args, "--numbers") {
        let given = parse(&spec).unwrap_or_else(|why| refuse(format!("--numbers: {why}")));
        eprintln!("numbers: every measured seat plays {given:?}");
        let _ = GIVEN.set(given);
    }
    if let Some(p) = text(args, "--number-draw") {
        let share = p
            .parse::<f64>()
            .ok()
            .filter(|share| *share > 0.0 && *share <= 1.0)
            .unwrap_or_else(|| {
                refuse(format!(
                    "--number-draw must be above 0 and at most 1, got {p}"
                ))
            });
        eprintln!(
            "numbers: every measured seat draws each of {} numbers low or high with probability {share}",
            NUMBERS.len()
        );
        let _ = DRAW.set(share);
    }
}

/// `NAME=VALUE,...`, every name one of [`NUMBERS`].
fn parse(spec: &str) -> Result<BTreeMap<String, f64>, String> {
    spec.split(',')
        .map(|pair| {
            let (name, value) = pair
                .split_once('=')
                .ok_or_else(|| format!("{pair} is not NAME=VALUE"))?;
            if !NUMBERS.iter().any(|number| number.name == name) {
                return Err(format!("no number is called {name}"));
            }
            let value = value
                .parse::<f64>()
                .ok()
                .filter(|value| value.is_finite())
                .ok_or_else(|| format!("{name}={value} is no number"))?;
            Ok((name.to_string(), value))
        })
        .collect()
}

/// Give a measured seat its numbers and return those that are not shipped.
/// Without either flag the seat is left as it was built.
pub(super) fn give(seed: u64, index: usize, ai: &mut AdvancedAi) -> BTreeMap<String, f64> {
    let mut numbers = DRAW
        .get()
        .map(|&share| draw(share, seed, index))
        .unwrap_or_default();
    if let Some(given) = GIVEN.get() {
        numbers.extend(given.clone());
    }
    if !numbers.is_empty() {
        ai.reweight(with_numbers(ai.weights(), &numbers));
    }
    numbers
}

/// The seat's own draw, from the game's seed and its major index, apart from
/// its genome draw.
fn draw(share: f64, seed: u64, index: usize) -> BTreeMap<String, f64> {
    let mut rng = Rng::new(
        seed.wrapping_mul(0xA076_1D64_78BD_642F)
            .wrapping_add(index as u64)
            .wrapping_add(0x1225_0047),
    );
    let mut drawn = BTreeMap::new();
    for number in NUMBERS {
        // Two draws each time, so one number's outcome never moves another's.
        let moved = rng.chance(share);
        let high = rng.chance(0.5);
        if moved {
            let value = if high { number.high } else { number.low };
            drawn.insert(number.name.to_string(), value);
        }
    }
    drawn
}

/// `weights` with `numbers` in place of its own. By way of the serialized
/// form, whose field names are the numbers' names.
fn with_numbers(weights: &Weights, numbers: &BTreeMap<String, f64>) -> Weights {
    let mut fields = serde_json::to_value(weights).expect("weights serialize");
    for (name, value) in numbers {
        fields[name] = (*value).into();
    }
    serde_json::from_value(fields).expect("weights read back")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields(weights: &Weights) -> serde_json::Value {
        serde_json::to_value(weights).expect("weights serialize")
    }

    /// Every number names a field of the genome, and its two values stand on
    /// either side of the shipped one.
    #[test]
    fn every_number_is_a_field_and_brackets_what_ships() {
        let shipped = fields(&Weights::default());
        for number in NUMBERS {
            let value = shipped[number.name].as_f64().expect(number.name);
            assert!(
                number.low < value && value < number.high,
                "{} ships as {value}",
                number.name
            );
        }
        let read = shipped
            .as_object()
            .expect("an object")
            .iter()
            .filter(|(name, value)| value.is_f64() && !name.starts_with("open"))
            .filter(|(_, value)| value.as_f64() != Some(0.0) || value.is_null())
            .count();
        // `attack_floor` ships as 0 and is drawn; the two appetites that ship
        // as 0 are set by genes and are not.
        assert_eq!(read + 1, NUMBERS.len());
    }

    /// The same seat of the same game draws the same numbers, another seat
    /// others, and the seat then plays exactly what the row says.
    #[test]
    fn a_draw_repeats_and_changes_only_what_it_names() {
        let drawn = draw(0.5, 2026122500, 3);
        assert_eq!(drawn, draw(0.5, 2026122500, 3));
        assert_ne!(drawn, draw(0.5, 2026122500, 4));
        assert!(drawn.len() > 10 && drawn.len() < NUMBERS.len() - 10);
        let shipped = fields(&Weights::default());
        let played = fields(&with_numbers(&Weights::default(), &drawn));
        for (name, value) in shipped.as_object().expect("an object") {
            match drawn.get(name) {
                Some(&number) => assert_eq!(played[name].as_f64(), Some(number), "{name}"),
                None => assert_eq!(&played[name], value, "{name}"),
            }
        }
    }

    #[test]
    fn an_unknown_number_is_refused() {
        assert!(parse("mil_per_city=1.5,p_wonder=2").is_ok());
        assert!(parse("soldiers=2").unwrap_err().contains("soldiers"));
        assert!(parse("p_wonder").is_err());
        assert!(parse("p_wonder=many").is_err());
    }
}
