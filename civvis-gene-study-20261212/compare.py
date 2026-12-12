#!/usr/bin/env python3
"""Validate and compare two matching CIVVIS game batches. Requires NumPy."""
import argparse
import collections
import csv
import gzip
import json
import math
import re
from pathlib import Path

import numpy as np


def require(condition, message):
    if not condition:
        raise ValueError(message)


def lines(path):
    opener = gzip.open if path.suffix == ".gz" else open
    with opener(path, "rt", encoding="utf8") as stream:
        for line in stream:
            if line.strip():
                yield json.loads(line)


def bootstrap(left, right, weights=None, transform=lambda x: x):
    """A ratio of sums. Resample whole game pairs with a common draw."""
    left, right = np.asarray(left, float), np.asarray(right, float)
    if weights is None:
        weights = np.ones(left.size)
    weights = np.asarray(weights, float)
    require(left.shape == right.shape == weights.shape and left.ndim == 1, "unpaired observations")
    require(np.all(np.isfinite([left, right, weights])), "invalid paired metric")
    require(np.all(weights >= 0), "negative weights")
    if not weights.sum():
        return None
    draws = np.random.default_rng(12122026).integers(left.size, size=(10000, left.size))
    denom = weights[draws].sum(axis=1)
    good = denom > 0
    require(good.any(), "no informative bootstrap replicates")
    a = transform(left.sum()/weights.sum())
    b = transform(right.sum()/weights.sum())
    delta = (transform(right[draws].sum(axis=1)[good]/denom[good])
             - transform(left[draws].sum(axis=1)[good]/denom[good]))
    lo, hi = np.percentile(delta, [2.5, 97.5])
    return dict(control=float(a), candidate=float(b), delta=float(b-a),
                low95=float(lo), high95=float(hi), pairs=len(left),
                informative=int(np.count_nonzero(weights)))


def summaries(pairs, metrics):
    results = {}
    for key in metrics:
        rows = [(r["control_"+key], r["candidate_"+key]) for r in pairs]
        clean = [(a,b) for a,b in rows if a is not None and b is not None]
        if clean:
            results[key] = bootstrap(*zip(*clean))
    return results


def select(row, names):
    return {k:row.get(k) if k=="victories_off" else row[k] for k in names}


def except_fields(row, names):
    return {k:v for k,v in row.items() if k not in names}


def read_race(path, seeds):
    games = {}
    for row in lines(path):
        seed = row["seed"]
        require(seed not in games, f"duplicate seed {seed}")
        games[seed] = row
    require(set(games) == set(seeds), f"wrong race seeds or incomplete batch in {path}")
    require(len({r["commit"] for r in games.values()}) == 1
            and re.fullmatch("[a-f0-9]{40}", games[seeds[0]]["commit"]), "mixed or unknown revisions")
    controls = ["arm","shape","difficulty","field","barbarians","seat","victories","play_on"]
    config = [select(games[s], controls) for s in seeds]
    require(all(cfg == config[0] for cfg in config), "mixed field within a batch")
    c=config[0]
    require(not c["arm"]["refused"] and c["arm"]["victory"]=="science" and c["seat"] == 0
            and c["shape"] == "6p Continents 74x46 cs9 online 250" and c["play_on"]
            and c["difficulty"]=="deity" and c["barbarians"]=="deity"
            and c["field"]["name"]=="calibrated" and c["victories"]=="science,culture,domination,score",
            "wrong field, missing treatments, or unexpected censoring")
    return games, config[0]


def race_metrics(game):
    done = game["finish"] is not None and game["finish"] <= 250
    first = game["first_victory"] or {}
    if first and first.get("ours") is not None:
        require(bool(first["ours"]) == bool(game["won"]), "unexpected first result")
    out = dict(restricted_landing=game["finish"] if done else 251, landed=int(done),
               win=int(game["won"]), won_science=int(game["won_science"]),
               spaceport=min(game["spaceport"].get("0") or 251, 251),
               eliminated=int(game["eliminated"]), cities_lost=game["cities_lost"],
               wall_seconds=game["secs"])
    for milestone in ("100","150"):
        mark = game["marks"].get(milestone)
        for metric in ("cities","pop","production","science","techs","culture","campuses","districts"):
            out[metric+milestone] = mark[0].get(metric) if mark and mark[0] else None
    return out


def compare_race(paths, seeds):
    (old, config), (new, check) = [read_race(p,seeds) for p in paths]
    require(config == check, "race configurations differ")
    def times(row):
        out=race_metrics(row)
        # Secondary decomposition added after the original Theater trial.
        # Apply the same finite horizon at every step. A city may have a
        # Spaceport before the seat has researched the later projects.
        for k in ("launch_earth_satellite","launch_moon_landing","launch_mars_colony","exoplanet_expedition"):
            value=row.get("our_projects",{}).get(k)
            out[k]=min(value,251) if value is not None else 251
        return out
    rows = []
    for seed in seeds:
        a,b = old[seed],new[seed]
        require(a["civs"] == b["civs"], f"rivals differ at {seed}")
        clean = lambda g: except_fields(g, {"commit","secs"})
        row = dict(seed=seed, civilization=a["civs"][0], changed=clean(a)!=clean(b))
        for key,g in (("control",a),("candidate",b)):
            row[key+"_victory"] = (g["first_victory"] or {}).get("victory")
            row.update({key+"_"+k:v for k,v in times(g).items()})
        rows.append(row)
    result = dict(arms=config, commits=[g[seeds[0]]["commit"] for g in (old,new)],
                  metrics=summaries(rows, times(old[seeds[0]])))
    result["first_results"] = {k:dict(collections.Counter(str(r[k+"_victory"]) for r in rows))
                               for k in ("control","candidate")}
    result["transitions"] = dict(collections.Counter(
        str(r["control_win"])+"->"+str(r["candidate_win"]) for r in rows))
    return result, rows


def read_screen(path, seeds, culture_only=False):
    data = lines(path)
    header = next(data)
    require(header["kind"] == "header" and not header["build"]["dirty"], "dirty or unknown build")
    build = header["build"]
    require(re.fullmatch("[a-f0-9]{40}",build["commit"])
            and all(re.fullmatch("[a-f0-9]{64}",build[k]) for k in ("genes_sha256","binary_sha256")),
            "missing commit or binary identity")
    expected = dict(players=6, width=74, height=46, map="continents", turns=250,
                    city_states=9, speed="online", difficulty="prince", barbarian_difficulty="deity",
                    all_seats=True, randomize_civs=True, design="independent", native_competitions=True,
                    player_contract="observed-player-v1", contested_field="", rivals="",
                    victory_mask="cycle:none,diplomatic,diplomatic+religious",
                    target_mix="culture" if culture_only else "civvis,science,culture,religion,diplomatic,domination,score")
    require(select(header,expected) == expected, "wrong field or game settings")
    require(header["batch"]["target_games"] == len(seeds) and header["start_seed"] == seeds[0]
            and header["batch"]["target_seats"] == 6*len(seeds)
            and header["batch"]["seed_first"]==seeds[0] and header["batch"]["seed_last"]==seeds[-1],
            "incomplete or wrong screen")
    n=len(header["genes"])
    require(len(set(header["genes"]))==len(header["prior"])==n, "bad registry or prior")
    frozen={i:str(int(p)) for i,p in enumerate(header["prior"]) if p in (0,1)}
    masks=([], ["diplomatic"], ["diplomatic","religious"])
    seats = collections.defaultdict(dict)
    for row in data:
        seed, chair = row["seed"],row["seat"]
        require(row["kind"]=="game" and chair not in seats[seed], f"duplicate seat at {seed}")
        require(not culture_only or row["player_target"]=="culture","unexpected strategy in Culture-only trial")
        genome=row["genome"]
        require(len(genome) == n and set(genome)<=set("01"), "genome mismatch")
        require(all(genome[i]==v for i,v in frozen.items()), f"background drift at {seed}:{chair}")
        require((row.get("victories_off") or [])==masks[seed%3], f"wrong victory mask at {seed}")
        require(row["game"]==seed-seeds[0], f"game index mismatch at {seed}")
        seats[seed][chair] = row
    require(set(seats) == set(seeds), "missing seeds")
    games = {}
    for seed, by_chair in seats.items():
        require(set(by_chair) == set(range(6)), f"missing seats at {seed}")
        game = [by_chair[i] for i in range(6)]
        for key in ("winner","victory","turn","secs","cpu_secs","difficulty","victories_off"):
            require(all(r.get(key)==game[0].get(key) for r in game), f"split {key} at {seed}")
        require(all(r["win"]==(r["winner"]==r["seat"]) for r in game),
                f"winner does not match win flags at {seed}")
        require(game[0]["winner"] is None or game[0]["winner"] in range(6), f"unknown winner at {seed}")
        require(game[0]["turn"]>0 and game[0]["cpu_secs"]>0, "missing timing")
        games[seed]=game
    return games,header


def seat_measures(seat):
    out={k:seat[k] for k in ("win","techs","cities","rank","units_lost","cities_lost",
                              "score_share","unordered_unit_turns","civilians_lost","science_end")}
    out["unordered_share"]=seat["unordered_unit_turns"]/max(seat["unit_turns"],1)
    m = next((r for r in seat["trajectory"] if r["turn"]==100),None)
    for key in ("cities","science","techs","culture","alive"):
        out[key+"100"]=m[key] if m else None
    return out


def compare_screen(paths, seeds, gene=None, culture_only=False):
    (old,h),(new,q) = [read_screen(p,seeds,culture_only) for p in paths]
    require(except_fields(h,{"build"})==except_fields(q,{"build"}), "screen configurations differ")
    require(h["build"]["genes_sha256"]==q["build"]["genes_sha256"], "registry drift")
    require(h["screened"]==([gene] if gene else []), "unexpected gene set")
    require(bool(h.get("deployment_genome"))==bool(not gene), "wrong sampling design")
    index = h["genes"].index(gene) if gene else None
    if gene:
        require(h["prior"][index]==0.5, "target probability differs from plan")
        require(all(p in (0,1) for i,p in enumerate(h["prior"]) if i!=index), "additional treatments")
    else:
        require(all(p in (0,1) for p in h["prior"]), "randomized negative control")
    results = dict(gene=gene, builds=[h["build"],q["build"]], mask=h["victory_mask"],
                   field=select(h, ["width","height","players","turns","city_states","speed","difficulty","map","target_mix"]))
    fields = ["game","seed","seat","genome","civ","difficulty","player_target","victories_off"]
    rows = []
    for seed in seeds:
        a,b = old[seed],new[seed]
        require([select(r,fields) for r in a]==[select(r,fields) for r in b],
                f"chair assignment or treatment drift at {seed}")
        clean = lambda g: [except_fields(s, {"secs","cpu_secs"}) for s in g]
        row = dict(seed=seed, changed=clean(a)!=clean(b), mask="+".join(a[0].get("victories_off") or []) or "none")
        if not gene:
            require(not row["changed"], f"negative control diverged at seed {seed}")
        on = [int(s["genome"][index]) for s in a] if gene else [0]*6
        mean = sum(on)/6
        row.update(enabled=sum(on), weight=sum((x-mean)**2 for x in on))
        if gene and not sum(on):
            require(not row["changed"], f"all-off game diverged at seed {seed}")
        for label,g in (("control_",a),("candidate_",b)):
            row[label+"winner"] = g[0]["winner"]
            row[label+"victory"] = g[0]["victory"]
            row[label+"turns"] = g[0]["turn"]
            row[label+"cpu_seconds"] = g[0]["cpu_secs"]
            row[label+"cpu_turn"] = g[0]["cpu_secs"]/g[0]["turn"]
            row[label+"wins_on"] = sum(y["win"] for x,y in zip(on,g) if x)
            row[label+"wins_off"] = sum(y["win"] for x,y in zip(on,g) if not x)
            if gene:
                measures = list(map(seat_measures,g))
                for metric in measures[0]:
                    row[label+metric+"_contrast"] = (
                        sum((x-mean)*s[metric] for x,s in zip(on,measures))
                        if all(s[metric] is not None for s in measures) else None)
        rows.append(row)
    results["metrics"] = summaries(rows, ["turns","cpu_seconds","cpu_turn"])
    logs = [np.log([r[prefix+"cpu_turn"] for r in rows]) for prefix in ("control_","candidate_")]
    results["metrics"]["relative_cpu_turn_pct"] = bootstrap(
        np.zeros(len(rows)), logs[1]-logs[0], transform=lambda x:100*np.expm1(x))
    if gene:
        for name in seat_measures(old[seeds[0]][0]):
            scale = 100 if name in ("win","score_share","alive100","unordered_share") else 1
            subset=[r for r in rows if all(r[k+name+"_contrast"] is not None for k in ("control_","candidate_"))]
            vals = [[scale*r[prefix+name+"_contrast"] for r in subset] for prefix in ("control_","candidate_")]
            results["metrics"][name+("_pp" if scale==100 else "")] = bootstrap(
                *vals, weights=[r["weight"] for r in subset])
        n = sum(r["enabled"] for r in rows)
        results["sample"] = dict(seats_on=n,seats_off=len(rows)*6-n)
        for label in ("control","candidate"):
            results["sample"][label+"_wins_on"] = sum(r[label+"_wins_on"] for r in rows)
            results["sample"][label+"_wins_off"] = sum(r[label+"_wins_off"] for r in rows)
        results["winner_changed"] = sum(r["control_winner"]!=r["candidate_winner"] for r in rows)
    return results, rows


def paired(mode,paths,seeds,gene=None,culture_only=False):
    require(mode in ("race","race-off","screen","off"), "unknown paired design")
    require(len(seeds)>0 and bool(gene)==(mode=="screen"),"pass --gene exactly for an active screen")
    if mode in ("race","race-off"):
        require(not culture_only,"invalid assignment in a Science trial")
        result,rows = compare_race(paths,seeds)
    else:
        result,rows = compare_screen(paths,seeds,gene,culture_only)
    result.update(mode=mode,games=len(rows),changed=sum(r["changed"] for r in rows),
                  first_seed=seeds[0],last_seed=seeds[-1])
    if mode=="race-off":
        require(not result["changed"],"race negative control diverged")
    return result,rows


def write_result(prefix,result,rows):
    prefix.parent.mkdir(parents=True,exist_ok=True)
    prefix.with_suffix(".json").write_text(json.dumps(result,indent=2,allow_nan=False)+"\n")
    with prefix.with_suffix(".csv").open("w",newline="") as out:
        writer = csv.DictWriter(out,fieldnames=rows[0].keys())
        writer.writeheader()
        writer.writerows(rows)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=["race","race-off","screen","off"])
    parser.add_argument("control",type=Path)
    parser.add_argument("candidate",type=Path)
    parser.add_argument("--seed",type=int, required=True)
    parser.add_argument("--games",type=int, required=True)
    parser.add_argument("--gene")
    parser.add_argument("--culture-only",action="store_true")
    parser.add_argument("--out",type=Path,required=True)
    args=parser.parse_args()
    seeds = range(args.seed,args.seed+args.games)
    result,rows=paired(args.mode,[args.control,args.candidate],seeds,args.gene,args.culture_only)
    write_result(args.out,result,rows)
    print(args.mode,args.games,"games",result["changed"],"changed")
    for k in ("restricted_landing","win","win_pp","relative_cpu_turn_pct"):
        v = result["metrics"].get(k)
        if v:
            print(k, " ".join(f"{m} {v[m]:.3f}" for m in ("control","candidate","delta","low95","high95")))

if __name__ == "__main__":
    main()
