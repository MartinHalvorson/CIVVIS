"""Verify the recording counts and arithmetic in the early trade study."""
from pathlib import Path
import csv, math, statistics as stats
from collections import Counter


def rows(label):
    with Path(__file__).with_name(label + ".csv").open(newline="", encoding="utf-8") as f:
        return list(csv.DictReader(f))


def totals(records, *keys):
    return [sum(float(row[key]) if "." in row[key] else int(row[key]) for row in records) for key in keys]


games = rows("recordings")
assert len(games) == len({g["game"] for g in games}) == 493
changed = rows("changed")
assert len(changed) == len({(r["game"], r["frame_index"]) for r in changed}) == 11
affected = {r["game"] for r in changed}
assert totals([g for g in games if g["game"] in affected], "frames") == [1756]
for label, expected in [("first", [151, 33743, 3, 2]), ("additional", [100, 22701, 1, 1]),
                        ("independent", [242, 55904, 7, 5])]:
    cases = [g for g in games if g["cohort"] == label]
    changes = [r for r in changed if r["cohort"] == label]
    assert {r["game"] for r in changes} <= {g["game"] for g in cases}
    result = [len(cases), *totals(cases, "frames"), len(changes), len({r["game"] for r in changes})]
    assert result == expected
    print(label, "games, frames, changed frames, changed games", *result)
    assert totals(cases, "routes_before")[0] - totals(cases, "routes_after")[0] == sum(
        bool(r["baseline"]) - bool(r["candidate"]) for r in changes
    )
assert totals([g for g in games if g["cohort"] == "first"], "starts") == [1016]
evaluations = [g for g in games if g["routes_production_removed"]]
assert len(evaluations) == 43
assert totals(evaluations, "frames", "routes_before", "routes_production_removed") == [9495, 285, 284]

offered = rows("offers")
verified = [r for r in offered if r["verified"] == "1"]
home = [r for r in verified if r["home"] == "1"]
choice = [r for r in verified if r["domestic_available"] == r["foreign_available"] == "1"]
early = [r for r in choice if int(r["turn"]) <= 40]
print("offers, verified orders, domestic, both available, chosen domestic, both through 40, chosen domestic",
      len(offered), len(verified), len(home), len(choice), *totals(choice, "home"), len(early), *totals(early,"home"))
assert [len(offered), len(verified), len(home), len(choice), *totals(choice, "home"), len(early),
        *totals(early, "home")] == [974,966,609,790,502,101,74]
dominated = [r for r in home if int(r["better_domestic"])]
assert len(dominated) == 8 and sum(int(r["taken_by_another"])>0 for r in dominated) == 7
for at_war in ["1", "0"]:
    starts = [r for r in home if r["at_war"] == at_war]
    print("War" if at_war == "1" else "Peace", *totals(starts,"absent_after_5"), "of", len(starts), "missing after 5")
for r in changed:
    if r["cohort"] == "independent":
        continue
    match = [q for q in offered if all(q[key] == r[key] for key in ["game","turn","frame","trader"])]
    # The additional cohort did not contribute to the original offer sample.
    if r["cohort"] == "first":
        assert len(match)==1 and match[0]["absent_next_turn"] == "1"
    assert r["absent_after_5"] == "1" and not r["candidate"]
    print(r["origin"],r["turn"],"verified",r["verified"])

quotes = rows("quoted")
for label in ("Production", "Food"):
    offers = [r for r in quotes if r["rule"] == label and r["production_off"] and r["production_on"]]
    for selected in [offers, [r for r in offers if r["original_verified"] == "True"]]:
        keys = ["domestic", "production", "food", "gold"]
        off, on = (totals(selected, *(k + "_" + s for k in keys)) for s in ("off", "on"))
        print(label, len(selected), keys, off, on, "mean differences",
              [round((b-a)/len(selected),2) for a,b in zip(off,on)])
cost = rows("cost")
assert len(cost) == 12
for k in ["inst", "cycle"]:
    delta = [100*math.log(int(r[k+"_after"])/int(r[k+"_before"])) for r in cost]
    print(k,"100 x mean log ratio, SE",round(stats.mean(delta),2),round(stats.stdev(delta)/len(cost)**0.5,2))
