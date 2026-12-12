#!/usr/bin/env python3
"""Recompute the December CIVVIS gene study at a fixed git revision. Python 3.10+."""
from pathlib import Path
from statistics import NormalDist
import argparse
import csv
import json
import math
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parent
BASE = "342f7659d859f774d910b0930709efd7103586d5"
FIELDS = {
    "win_pp": ("adjusted_pp", "adjusted_se_pp"),
    "raw_win_pp": ("win_delta_pp", "win_se_pp"),
    "cpu_pct": ("compute_cost_pct", "compute_cost_se_pct"),
    "game_pct": ("time_cost_pct", "time_cost_se_pct"),
    "score_share_pp": ("share_delta_pp", "share_se_pp"),
}
DIRECT = ("science_pace", "science_end", "techs_end", "techs_boosted_share_pp",
          "civics_inspired_share_pp", "cities_taken", "cities_lost",
          "civilians_lost", "units_lost", "units_lost_to_barbarians")


def write_csv(path, rows):
    with path.open("w", newline="", encoding="utf8") as stream:
        out = csv.DictWriter(stream, fieldnames=rows[0])
        out.writeheader()
        out.writerows(rows)


def pool(pairs):
    """Fixed-effect descriptive estimate over disjoint published game sets."""
    observations = [(m, s) for m, s in pairs if m is not None and s is not None and s > 0]
    if not observations:
        return None, None, None, 0, 0
    w = sum(1/s**2 for _, s in observations)
    mean = sum(m/s**2 for m, s in observations) / w
    se = w**-0.5
    return mean, se, mean/se, len(observations), sum(m > 0 for m, _ in observations)


def pool_cost(pairs):
    """Undo the reporter's expm1 and delta method, pool log changes, then convert back."""
    estimates = []
    for pct,se in pairs:
        if pct is None or se is None or se <= 0:
            continue
        if pct <= -100:
            raise ValueError("Timing ratio must be positive")
        estimates.append((math.log1p(pct/100), se/(100+pct)))
    m,s,z,n,pos=pool(estimates)
    if not n:
        return m,s,z,n,pos
    return 100*math.expm1(m),100*math.exp(m)*s,z,n,pos


def descriptions(read, registry):
    """Use the project's own short descriptions from the frozen source, including unranked rows."""
    from genes import _doc_index, _ENABLE_FN_DOC, _FIELD_DOC, _first_sentence
    toggles = _doc_index(read("src/ai/advanced/treatment_flags.rs"), _ENABLE_FN_DOC)
    fields = _doc_index(read("src/ai/advanced.rs")+"\n"+read("src/ai.rs"),_FIELD_DOC)
    out = {}
    for g in registry:
        docs = [doc for doc in (toggles.get(g.toggle), fields.get(g.field)) if doc]
        sentences = [_first_sentence(x) for x in docs]
        preferred = [s for s in sentences if s and not s.startswith("See ") and "; see " not in s]
        sentence = (preferred or sentences or [""])[0]
        # The registry often repeats the name before the first useful word.
        body = re.sub(r"^(?:Opt-in (?:gene )?)?`"+re.escape(g.tag)+r"`:\s+", "", sentence)
        if body != sentence and body:
            body = body[0].upper() + body[1:]
        out[g.tag] = body
    return out


def sensitivity(pairs):
    """Show between-batch heterogeneity, random-effects and one-batch exclusions."""
    xs = [(m,s) for m,s in pairs if m is not None and s is not None and s > 0]
    keys = ("i2_pct", "between_batch_variance", "random_win_pp", "random_se",
            "leave_one_out_low", "leave_one_out_high")
    if len(xs)<2:
        return dict.fromkeys(keys)
    mean = pool(xs)[0]
    w = [1/s**2 for m,s in xs]
    q = sum((m-mean)**2/s**2 for m,s in xs)
    df = len(xs)-1
    tau2 = max(0., (q-df)/(sum(w)-sum(v*v for v in w)/sum(w)))
    mu, se, *_ = pool((m, (s*s+tau2)**.5) for m,s in xs)
    omitted = [pool(xs[:i]+xs[i+1:])[0] for i in range(len(xs))]
    return dict(zip(keys, [100*max(0.,1-df/q) if q else 0.,tau2,mu,se,min(omitted),max(omitted)]))


def values(row):
    result = {key: (row.get(x), row.get(y)) for key, (x,y) in FIELDS.items()}
    for key in DIRECT:
        value = row.get(key) or (row.get("unit_ledger") or {}).get(key) or {}
        result[key] = value.get("diff"), value.get("se")
    return result


def collect_contrasts(d, variants, lanes):
    """Use reported errors for direct comparisons within a batch, retaining cluster covariance."""
    for f in d["families"]:
        cells = {c["label"]:c for c in f["cells"]}
        if (len(cells) != len(f["cells"]) or set(cells) != {"off", *f["versions"]}
                or sum(c["seats"] for c in cells.values()) != d["seats"]):
            raise ValueError(f"Invalid family cells in {f['base']}")
        seen = set()
        for contrast in f["contrasts"]:
            a, b = contrast["a"], contrast["b"]
            if (a,b) in seen or a==b:
                raise ValueError("Invalid family comparison")
            seen.add((a,b))
            if not cells[a]["seats"] or not cells[b]["seats"]:
                continue
            delta = 100*(cells[b]["win"] - cells[a]["win"])
            if not math.isclose(delta, contrast["win_delta_pp"], abs_tol=1e-6):
                raise ValueError(f"Inconsistent contrast for {a} and {b}")
            variants.setdefault((f["base"],a,b),[]).append(
                (contrast["win_delta_pp"],contrast["win_se_pp"],cells[a]["seats"],cells[b]["seats"]))
    m = d.get("victory_masks")
    if m:
        seen = set()
        for r in m["lane_genes"]:
            key = (r["lane"],r["tag"])
            if key in seen or r["open_seats"]+r["closed_seats"] != d["seats"]:
                raise ValueError(f"Invalid lane counts for {key}")
            seen.add(key)
            if r["open_seats"] and r["closed_seats"]:
                lanes.setdefault(key,[]).append(r)


def direct_comparisons(variants, lanes):
    versions = []
    for (base,a,b),pairs in sorted(variants.items()):
        m,se,z,n,pos = pool((v,s) for v,s,_,_ in pairs)
        if n:
            versions.append(dict(family=base,reference=a,version=b,batches=n,
                seats_reference=sum(row[2] for row in pairs),seats_version=sum(row[3] for row in pairs),
                win_pp=m,win_se_pp=se,win_z=z,positive=pos))
    splits = []
    for (lane,tag),entries in sorted(lanes.items()):
        row = dict(lane=lane,gene=tag,batches=len(entries),
                   open_seats=sum(r["open_seats"] for r in entries),
                   closed_seats=sum(r["closed_seats"] for r in entries))
        for name,source in [("open","open_win_delta"),("closed","closed_win_delta"),
                            ("gap","open_minus_closed")]:
            error = source.removesuffix("_delta")+"_se_pp"
            x,s,z,n,pos = pool((r[source+"_pp"],r[error]) for r in entries)
            if not n:
                break
            row[name+"_pp"],row[name+"_se_pp"],row[name+"_z"] = x,s,z
        else:
            splits.append(row)
    for rows,stat in ((versions,"win_z"),(splits,"gap_z")):
        for r in rows:
            r["bonferroni_p"] = min(1.,len(rows)*math.erfc(abs(r[stat])/math.sqrt(2.)))
    return versions, splits


def pool_reports(files,read,deployment,forced):
    """Pool the original inputs identically from Git or a copy of the published reports."""
    if not files:
        raise SystemExit("No standard continuous reports for this month.")
    batches, stats, family, history = [], {}, {}, {}
    variants, lanes = {}, {}
    for filename in sorted(files, key=lambda f: f.rsplit("-total-seats-",1)[-1]):
        path = "docs/gene_screens/" + filename
        d = json.loads(read(path))
        h = d["profile"]
        if (d.get("cost_clock"), d["shape"], h["players"], h["map"], h["difficulty"],
            h["width"], h["height"], h["speed"], h["turns"], h["all_seats"],
            h["design"], h["city_states"], h["native_competitions"], h["player_contract"]) != (
                "cpu", "standard", 6, "continents", "prince", 74, 46, "online",
                250, True, "independent", 9, True, "observed-player-v1"):
            raise ValueError(f"Incompatible field or clock in {path}")
        b = h["batch"]
        lo, hi = b["seed_first"], b["seed_last"]
        if hi < lo or any(max(s["seed_first"],lo) <= min(s["seed_last"],hi) for s in batches):
            raise ValueError(f"Invalid or overlapping seed range in {path}")
        if d["seats"] != 6*d["games"] or h["build"]["dirty"]:
            raise ValueError(f"Incomplete seats or dirty binary in {path}")
        batches.append(dict(file=path, commit=h["build"]["commit"], games=d["games"],
                            seats=d["seats"], genes=len(d["genes"]), seed_first=lo, seed_last=hi,
                            victory_mask=h["victory_mask"] or "none", targets=h["target_mix"],
                            partial=d["batch"].get("partial"), checksum=h["build"]["binary_sha256"]))
        collect_contrasts(d,variants,lanes)
        for group in h["families"]:
            for tag in group:
                family[tag] = group[0]
        seen = set()
        for row in d["genes"]:
            tag = row["tag"]
            if tag in seen or row["n_on"] + row["n_off"] != d["seats"]:
                raise ValueError(f"Bad treatment counts in {path} for {tag}")
            seen.add(tag)
            stats.setdefault(tag, []).append((h["victory_mask"] or "none", values(row),
                                              row["n_on"], row["n_off"]))
            history.setdefault(tag, []).append([len(batches)-1,row["n_on"],
                *[round(row[k],5) if row.get(k) is not None else None for k in
                  ("adjusted_pp","adjusted_se_pp","compute_cost_pct")]])
    # One conservative family-wise filter over all versions screened.
    cutoff = NormalDist().inv_cdf(1 - 0.025/len(stats))
    genes = []
    for tag, readings in sorted(stats.items()):
        result = dict(gene=tag, family=family.get(tag,""), deployed=int(tag in deployment),
                      listed_live=int(tag in forced), seats_on=sum(r[2] for r in readings),
                      seats_off=sum(r[3] for r in readings))
        for key in (*FIELDS, *DIRECT):
            estimate=pool_cost if key in ("cpu_pct","game_pct") else pool
            mean, se, z, n, pos = estimate(r[1][key] for r in readings)
            result.update({key: mean, key+"_se":se, key+"_z":z,
                           key+"_batches":n, key+"_positive":pos})
        for split in ("all_open", "cycle"):
            subset = [r[1]["win_pp"] for r in readings if (r[0]=="none") == (split=="all_open")]
            mean, se, _, n, _ = pool(subset)
            result.update({split+"_win_pp":mean, split+"_se":se, split+"_batches":n})
        result["screen_flag"] = ("positive" if result["win_pp"] > 0 else "negative") if (
            result["win_pp_z"] is not None and abs(result["win_pp_z"]) >= cutoff) else ""
        result.update(sensitivity(r[1]["win_pp"] for r in readings))
        genes.append(result)
    versions, splits = direct_comparisons(variants,lanes)
    return batches, genes, versions, splits, history, cutoff


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--repo", type=Path, default=Path.cwd(), help="a CIVVIS Git checkout")
    p.add_argument("--rev", default=BASE)
    p.add_argument("--month", default="2026-12", help="UTC report filename prefix")
    p.add_argument("--out", type=Path, default=ROOT / "data")
    a = p.parse_args()
    if not re.fullmatch(r"\d{4}-\d\d", a.month):
        p.error("--month must be YYYY-MM")
    a.out.mkdir(parents=True, exist_ok=True)

    def git(*args):
        return subprocess.check_output(["git", "-C", str(a.repo), *args]).decode("utf8")

    commit = git("rev-parse", "--verify", "--end-of-options", a.rev+"^{commit}").strip()
    def read(path):
        return git("show", f"{commit}:{path}")

    deployment = set(json.loads(read("docs/gene_ledger.json"))["rules"]["deployment_genome"])
    forced = set(re.split(r"[,\s]+", read("deploy/live-force-on.txt").strip()))
    files = [f for f in git("ls-tree", "--name-only", f"{commit}:docs/gene_screens").splitlines()
             if f.startswith(a.month+"-") and "-standard-continuous-" in f and f.endswith(".json")]
    batches,genes,versions,splits,history,cutoff=pool_reports(files,read,deployment,forced)
    write_csv(a.out/"batches.csv", batches)
    if versions:
        write_csv(a.out/"versions.csv",versions)
    if splits:
        write_csv(a.out/"victories.csv",splits)
    sys.path.insert(0,str(a.repo.resolve()/"tools"))
    from genes import genes_from_text
    registry = genes_from_text(read("src/ai/advanced/genes.rs"))
    docs = descriptions(read,registry)
    fields = {g.tag:g.field for g in registry}
    for g in genes:
        g["description"]=docs.get(g["gene"],"")
        g["field"]=fields.get(g["gene"],"")
    write_csv(a.out/"genes.csv", genes)
    present = {g.tag for g in registry if g.screenable}
    coverage = [dict(gene=g.tag, field=g.field, kind=g.kind.removeprefix("Kind::"),
                     screenable=int(g.screenable), deployment_list=int(g.tag in deployment),
                     live_force_list=int(g.tag in forced), reports=len(history.get(g.tag,[])),
                     description=docs[g.tag],
                     coverage=("fixed host row" if not g.screenable else
                               "screened" if g.tag in history else "no report in window"))
                for g in registry]
    write_csv(a.out/"registry.csv",coverage)
    summary = dict(revision=commit, month=a.month, batches=len(batches),
                   games=sum(b["games"] for b in batches), seats=sum(b["seats"] for b in batches),
                   genes=len(genes), bonferroni_z=cutoff, registered=len(coverage),
                   screenable=len(present), fixed=len(registry)-len(present),
                   covered=len(present & set(history)), uncovered=len(present - set(history)),
                   versions=len(versions), victory_splits=len(splits),
                   positive=sum(g["screen_flag"]=="positive" for g in genes),
                   negative=sum(g["screen_flag"]=="negative" for g in genes))
    (a.out/"summary.json").write_text(json.dumps(summary, indent=2)+"\n")
    print(json.dumps(summary))
    if (ROOT/"explorer.html.in").exists():
        keys = ("gene","family","deployed","listed_live","seats_on","seats_off","win_pp",
                "win_pp_se","win_pp_z","win_pp_batches","win_pp_positive","cpu_pct","cpu_pct_se",
                "raw_win_pp","science_pace","science_end","cities_lost","techs_boosted_share_pp",
                "all_open_win_pp","cycle_win_pp","screen_flag","i2_pct","random_win_pp",
                "random_se","leave_one_out_low","leave_one_out_high","cities_taken",
                "units_lost","civilians_lost","techs_end","game_pct","description","field")
        rows = [{k:round(r[k],5) if isinstance(r[k],float) else r[k] for k in keys} for r in genes]
        extras = [dict(gene=r["gene"],family="",field=r["field"],deployed=r["deployment_list"],
                       listed_live=r["live_force_list"],description=r["description"],
                       coverage=r["coverage"],fixed=not r["screenable"]) for r in coverage if not r["reports"]]
        data = dict(summary=summary,genes=rows,history=history,batches=batches,extras=extras,
                    versions=versions,splits=splits)
        template = (ROOT/"explorer.html.in").read_text()
        write_explorer(a.out,template,data)


def write_explorer(folder, template, data):
    startup=folder/"startup.csv"
    if startup.exists() and data["summary"]["revision"]==BASE:
        with startup.open(newline="") as f:
            rows={r["gene"]:r for r in csv.DictReader(f)}
        for g in data["genes"]+data["extras"]:
            reported=rows[g["gene"]]
            for cohort in ("all","science","culture","matched"):
                g["reported_"+cohort]=int(reported[cohort+"_treatments"])
            g["forced_count"]=int(reported["all_forced"])
    published=folder/"registry-update.csv"
    if published.exists() and data["summary"]["revision"]==BASE:
        with published.open(newline="") as f:
            data["published"]={r["gene"]:dict(deployed=int(r["now_deployed"]),
                    listed_live=int(r["now_forced"]),**(dict(added=True,field=r["field"],
                    description=r["description"]) if int(r["new"]) else {}))
                for r in csv.DictReader(f)}
    if (folder/"third.csv").is_file() and data["summary"]["revision"]==BASE:
        data["finalCheck"]=json.loads((folder/"third.json").read_text())
        with (folder/"third.csv").open(newline="") as f:
            data["third"]={r["gene"]:[float(r[k]) if r[k] else None for k in
                 ("next_pp","next_se_pp","next_cpu_pct","revised_deployment","bonferroni_p")]
                 for r in csv.DictReader(f)}
        with (folder/"registry-7152.csv").open(newline="") as f:
            data["recent"]={r["gene"]:dict(deployed=int(r["now_deployed"]),
                 listed_live=int(r["now_forced"]),**(dict(added=True,field=r["field"],
                 description=r["description"]) if int(r["new"]) else {}))
                 for r in csv.DictReader(f)}
    for group,key in (("uncovered","pilot"),("publication","newPilot")):
        estimates=folder.parent/"experiments"/group/"estimates.csv"
        data.pop(key,None)
        if estimates.exists() and data["summary"]["revision"]==BASE:
            with estimates.open(newline="") as f:
                data[key]={r["gene"]:{k:float(r[k]) if r[k] else None for k in
                                 ("seats_on","seats_off","wins_on","wins_off","raw_pp","raw_se_pp")}
                               for r in csv.DictReader(f)}
    payload = json.dumps(data,separators=(",",":"),allow_nan=False).replace("<",r"\u003c")
    (folder/"genes.html").write_text(template.replace("/*DATA*/",payload))


if __name__ == "__main__":
    main()
