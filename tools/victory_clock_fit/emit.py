"""Write the fitted clocks where the engine reads them.

`clock_model.json` is the record of a fit: every regime's model, how it scored on the games held
out of it, and a few rows of readings with the answer they must give. `clock_model.rs` is the
same models as Rust constants; a unit test in `learned_clock.rs` holds the two together.
"""
import json
import math
import shutil
import subprocess

# `Regime::ALL` in src/ai/advanced/victory_portfolio/learned_clock.rs, in its order.
REGIMES = ["science_flight", "science_build", "culture", "religion", "religion_open",
           "diplomacy", "diplomacy_open", "domination", "science_unseen", "science_unmet"]
DIGITS = 6


# Constants clippy's `approx_constant` refuses to see written out. A count of one or of nine reads
# as ln 2 or ln 10 on the clocks' scale, so these turn up among the ranges.
NAMED = [math.pi, math.e, math.tau, math.log(2), math.log(10), math.log2(math.e),
         math.log10(math.e), math.log2(10), math.log10(2), math.sqrt(2), 1 / math.sqrt(2),
         math.pi / 2, math.pi / 3, math.pi / 4, math.pi / 6, math.pi / 8, 1 / math.pi,
         2 / math.pi, 2 / math.sqrt(math.pi)]


def rounded(value):
    """A weight as stored: six significant digits, the same in the record and in Rust, and a
    hair off any constant the standard library names."""
    value = float(f"{value:.{DIGITS}g}")
    if any(abs(abs(value) - named) < 2e-5 * named for named in NAMED):
        value = float(f"{value * (1 + 1e-4):.{DIGITS}g}")
    return value + 0.0      # no negative zero


def tidy(model):
    out = dict(model)
    for key in ("low", "high", "mean", "scale", "linear", "out"):
        out[key] = [rounded(v) for v in model[key]]
    out["hidden"] = [[rounded(v) for v in row] for row in model["hidden"]]
    out["bias"] = rounded(model["bias"])
    return out


def literal(value):
    text = repr(float(value))
    if "e" in text or "E" in text:
        mantissa, exponent = text.lower().split("e")
        if "." not in mantissa:
            mantissa += ".0"
        return f"{mantissa}e{int(exponent)}"
    return text if "." in text else text + ".0"


def array(values):
    return "&[" + ", ".join(literal(v) for v in values) + "]"


# The roads in the order the engine lists them (`VictoryTarget`), by the names it gives them.
ROADS = ["science", "culture", "religious", "diplomatic", "domination", "score"]


def table_lines(name, by_table, doc):
    """A lent table's line for each road it has one on: the road as `VictoryTarget::as_str`
    names it, then the line's bias and slope."""
    out = [f"/// {line}" for line in doc]
    out.append(f"pub(super) static {name}: [TableLines; {len(by_table)}] = [")
    for key in sorted(by_table, key=lambda key: [int(part) for part in key.split(",")]):
        a, b, c = (int(part) for part in key.split(","))
        out += ["    (", f"        ({a}, {b}, {c}),", "        &["]
        for road, (bias, slope) in sorted(by_table[key].items(), key=lambda line: ROADS.index(line[0])):
            out.append(f"            (\"{road}\", {literal(bias)}, {literal(slope)}),")
        out += ["        ],", "    ),"]
    return out + ["];", ""]


def tables(name, shapes, doc):
    lines = [f"/// {line}" for line in doc]
    lines.append(f"pub(super) static {name}: [(usize, u32, usize); {len(shapes)}] = [")
    for start in range(0, len(shapes), 6):
        lines.append("    " + " ".join(f"({a}, {b}, {c})," for a, b, c in shapes[start:start + 6]))
    return lines + ["];", ""]


# A thing of the player's own in a setup, as the record names it and as `Setting` does.
SETTINGS = {"start_era": "StartEra", "map_size_smaller": "MapSmaller", "map_size_larger": "MapLarger",
            "longer_turn_limit": "LongerTurnLimit", "shorter_turn_limit": "ShorterTurnLimit",
            "required_victories": "VictoriesNeeded", "teams": "Teams"}


def settings(name, listed, doc):
    lines = [f"/// {line}" for line in doc]
    lines.append(f"pub(super) static {name}: [(Setting, usize); {len(listed)}] = [")
    lines += [f"    (Setting::{SETTINGS[kind]}, {int(value)})," for kind, value in listed]
    return lines + ["];", ""]


def reach(name, carried, doc):
    """How far a fit of conquests is carried to a setup of the player's own, as the engine
    holds it (`ConquestReach`)."""
    beside = carried.get("beside", {})

    def listed(field, pairs):
        return ([f"    {field}: &["]
                + [f"        (Setting::{SETTINGS[kind]}, {int(value)})," for kind, value in pairs] + ["    ],"])

    def flag(on):
        return "true" if on else "false"

    return ([f"/// {line}" for line in doc] + [f"pub(super) static {name}: ConquestReach = ConquestReach {{"]
            + listed("reads", carried.get("reads", []))
            + [f"    under_mercy: {flag(carried.get('mercy_rule'))},",
               f"    together: {int(carried.get('at_once', 0))},"]
            + listed("reads_beside", beside.get("reads", []))
            + [f"    under_mercy_beside: {flag(beside.get('mercy_rule'))},", "};", ""])


def table(name, models):
    lines = [f"pub(super) static {name}: [Model; {len(REGIMES)}] = ["]
    for regime in REGIMES:
        model = models.get(regime)
        lines.append(f"    // {regime}")
        lines.append("    Model {")
        if model is None:
            for key in ("index", "low", "high", "mean", "scale", "linear", "hidden", "out"):
                lines.append(f"        {key}: &[],")
            lines.append("        bias: 0.0,")
        else:
            lines.append("        index: &[" + ", ".join(str(int(i)) for i in model["index"]) + "],")
            for key in ("low", "high", "mean", "scale", "linear"):
                lines.append(f"        {key}: {array(model[key])},")
            lines.append("        hidden: &[")
            for row in model["hidden"]:
                lines.append(f"            {array(row)},")
            lines.append("        ],")
            lines.append(f"        out: {array(model['out'])},")
            lines.append(f"        bias: {literal(model['bias'])},")
        lines.append("    },")
    return lines + ["];"]


def rust(record):
    mirror = record["mirror"]
    lines = [
        "//! The fitted victory clocks: for the engine's own games, for mirrored games of",
        "//! Civilization VI, for games with a setup of the player's own and for games only",
        "//! conquest can win at a table of two and of three, one model for each `Regime` in",
        "//! its own order, and the tables and setups each fit is published at.",
        "//!",
        "//! GENERATED by `tools/victory_clock_fit/fit.py` from",
        "//! `tools/victory_clock_fit/clock_model.json`; do not edit by hand.",
        "",
        "use super::learned_clock::{ConquestReach, Model, Setting, TableLines};",
        "",
    ]
    lines += tables("TABLES", record["tables"]["published"],
                    ["Every table the fit of the engine's own games speaks for, as the majors",
                     "dealt, the game's turn limit and the difficulty's rung, in that order and",
                     "sorted."])
    small = mirror.get("small_tables", {}).get("published", [])
    lines += tables("MIRROR_TABLES", sorted(mirror["tables"]["published"] + small),
                    ["The same for the fit of mirrored games of Civilization VI: the tables carried",
                     "on forty games and more, and the ones with fewer whose own games read closer",
                     "by it beyond chance."])
    lines += tables("MIRROR_BORROWED_TABLES", mirror.get("borrowed", {}).get("tables", []),
                    ["The tables a mirrored game is read at by the fit of the engine's own games:",
                     "the mirror's own fit is not published there, and on the mirrored games",
                     "recorded there the borrowed clocks were the closer."])
    lines += tables("CONQUEST_TABLES", record.get("conquest", {}).get("tables", {}).get("published", []),
                    ["The tables of two the Domination road has a fitted clock at, in a game of the",
                     "engine's own that only conquest can win: the speeds and difficulties whose",
                     "games read closer by that clock than by the forecaster's."])
    lines += tables("CONQUEST_OF_THREE_TABLES",
                    record.get("conquest_of_three", {}).get("tables", {}).get("published", []),
                    ["The tables of three it has one at, by the fit of the games only conquest can",
                     "win played at that size."])
    lines += table_lines("MIRROR_BORROWED_LINES", mirror.get("borrowed", {}).get("lines", {}),
                         ["The line a lent table's clock is read through on a road, where the table's",
                          "own mirrored games put one on it: log(turns + 3) = bias + slope * log(the",
                          "lent clock + 3), at the fitted speed."])
    own = record.get("setups", {}).get("readers", {})
    lines += settings("PLAYED_READS", own.get("played", []),
                      ["Each thing of the player's own in a game's setup, and how far it is set, that",
                       "the fit of the engine's own games reads the game by when nothing else is",
                       "set: games played so, which that fit never saw, read closer by it than by the",
                       "forecaster, and no further than by the fit that reads the setup."])
    lines += settings("SET_UP_READS", own.get("set_up", []),
                      ["Each thing of the player's own, and how far it is set, that the fit with the",
                       "setup among its readings speaks for: games played so read closer by it than",
                       "by the forecaster, each by a fit made without it, and so did every value on",
                       "the way."])
    apart = own.get("apart", [])
    lines += ["/// Two things of the player's own that fit does not speak for together, though it",
              "/// does for each: games played with both read no closer by it than by the",
              "/// forecaster.",
              f"pub(super) static SET_UP_APART: [(Setting, Setting); {len(apart)}] = ["]
    lines += [f"    (Setting::{SETTINGS[one]}, Setting::{SETTINGS[other]})," for one, other in apart]
    lines += ["];", ""]
    lines += ["/// How many of those a game can have at once and that fit still speak for it:",
              "/// games played with several together read closer by it that many at a time.",
              f"pub(super) static SET_UP_TOGETHER: usize = {max(1, int(own.get('together', 1)))};",
              "",
              "/// ... and how many at once it speaks for on the roads the forecaster has a clock",
              "/// of its own for, at the stock table: games played with more together read",
              "/// closer so, where its far-off clocks on the other roads kept them from reading",
              "/// closer outright.",
              "pub(super) static SET_UP_TOGETHER_WHERE_PRICED: usize = "
              f"{max(1, int(own.get('together', 1)), int(own.get('together_where_priced', 1)))};",
              "",
              "/// How many at once at a table other than the stock one: on every road, and on",
              "/// the roads the forecaster has a clock for. Games played so at other tables",
              "/// read closer by it that many at a time, and never more than at the stock one.",
              f"pub(super) static SET_UP_TOGETHER_ELSEWHERE: usize = {max(1, int(own.get('together_elsewhere', 1)))};",
              "pub(super) static SET_UP_TOGETHER_ELSEWHERE_WHERE_PRICED: usize = "
              f"{max(1, int(own.get('together_elsewhere', 1)), int(own.get('together_elsewhere_where_priced', 1)))};",
              "",
              "/// Whether a setup of the player's own is read by a fit at every table the fit",
              "/// of the engine's own games is published at, or at the stock table only: games",
              "/// with setups of their own played at other tables read closer by it there.",
              "pub(super) static OWN_SETUPS_AT_EVERY_TABLE: bool = "
              f"{'true' if own.get('every_table') else 'false'};",
              "",
              "/// Whether a fit speaks for a game under the Mercy Rule: one is its twin without",
              "/// the rule cut short, so it does once games played both ways bore that out.",
              "pub(super) static MERCY_RULE: bool = "
              f"{'true' if record.get('setups', {}).get('mercy_rule', {}).get('carried') else 'false'};",
              ""]
    lines += settings("MIRROR_OWN_LIMITS", mirror.get("own_limit", {}).get("reads", []),
                      ["Each turn limit of the player's own, and how far it is set, that the fit of",
                       "mirrored games reads a mirrored game by when nothing else is set: the limits",
                       "the fit of the engine's own games reads alone, once the mirrored games",
                       "recorded with them, which that fit never saw, read closer by it than by the",
                       "forecaster."])
    lines += reach("CONQUEST_REACH", record.get("conquest", {}).get("own_setup", {}),
                   ["How far the fit of conquests at a table of two is carried to a setup of the",
                    "player's own: each thing, and how far it is set, that it reads a game by when",
                    "nothing else is set (games played so read closer by its clock than by the",
                    "forecaster's, each by a fit made without it, and so did every value on the",
                    "way), whether it speaks for one under the Mercy Rule, how many things at once",
                    "it speaks for (the Mercy Rule counted as one; every combination of that many,",
                    "and of fewer, read closer), and the same for a thing with something else set",
                    "beside it."])
    lines += reach("CONQUEST_OF_THREE_REACH", record.get("conquest_of_three", {}).get("own_setup", {}),
                   ["The same for the fit of conquests at a table of three, by the games of three",
                    "played with a setup of the player's own."])
    wait = float(record.get("set_up", {}).get("wait_behind", {}).get("turns", 0))
    lines += ["/// In a game that asks more than one victory of its winner, the turns, at the",
              "/// fitted speed, that a road waits behind a seat's soonest for each road ahead of",
              "/// it the seat has to finish first: the wait that brought the soonest clock",
              "/// closest to the end of the games that ask two.",
              f"pub(super) static WAIT_BEHIND: f64 = {wait!r};",
              ""]
    lines += table("MODELS", record["models"]) + [""]
    lines += table("MIRROR_MODELS", mirror["models"]) + [""]
    lines += table("SET_UP_MODELS", record.get("set_up", {}).get("models", {})) + [""]
    lines += table("CONQUEST_MODELS", record.get("conquest", {}).get("models", {})) + [""]
    lines += table("CONQUEST_OF_THREE_MODELS", record.get("conquest_of_three", {}).get("models", {}))
    return "\n".join(lines) + "\n"


def plain(value):
    """A record as strict JSON holds it: a figure nothing was measured for (a road no game of
    a field was won by) is null, where Python would write a bare NaN."""
    if isinstance(value, dict):
        return {key: plain(item) for key, item in value.items()}
    if isinstance(value, (list, tuple)):
        return [plain(item) for item in value]
    if isinstance(value, float) and not math.isfinite(value):
        return None
    return value


def write(record, json_path, rust_path):
    with open(json_path, "w") as handle:
        json.dump(plain(record), handle, indent=1, sort_keys=True, allow_nan=False)
        handle.write("\n")
    with open(rust_path, "w") as handle:
        handle.write(rust(record))
    if shutil.which("rustfmt"):
        subprocess.run(["rustfmt", "--edition", "2021", rust_path], check=True)
