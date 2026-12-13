#!/usr/bin/env python3
"""Render a short, reproducible account of the measured changes and integration decisions."""
import argparse
import csv
import json
from pathlib import Path

from compare import require
from integration import snapshot
from retest import ROOT,TRIALS

DATA=ROOT/"data"
EXP=ROOT/"experiments"
NAMES={
    "frames":"Finish ordinary orders",
    "charge":"Final Builder job, strict safety",
    "charge-holdout":"Strict safety, fresh maps",
    "charge-risk":"Final Builder job, Barbarian safety",
    "cards":"Culture wildcards",
    "theater":"Defensive Theater priority",
    "theater-holdout":"Theater, fresh maps",
    "housing":"Neighborhood timing, first version"
}


def get(file):
    return json.loads(file.read_text())


def signed(value,digits=2):
    return (f"{value:+.{digits}f}" if abs(value)>=.5*10**(-digits) else f"{0:.{digits}f}").replace("-","−")


def label(key,mode):
    return f"[{NAMES[key]}](experiments/{key}/{mode}.csv)"


def format_change(m,scale=1):
    return (f"{signed(m['delta']*scale)} " +
            f"[{signed(m['low95']*scale)}, {signed(m['high95']*scale)}]")


def assemble(preview=False):
    revisions=snapshot()
    count=lambda state:sum(r["status"]==state for r in revisions)
    opened=count("ready")+count("draft")
    status=f"{count('merged')} merged, {count('closed')} withheld"
    if opened:
        status+=f", {opened} open"
    with (DATA/"precision.csv").open() as f:
        values={(row["trial"],row["mode"]):row for row in csv.DictReader(f)}
    expected={(k,m) for k,t in TRIALS.items() for m in ("race","screen") if t.batch(m)}
    require(preview or expected==values.keys(),"missing results")
    narrative=[]
    add=narrative.append
    add("# CIVVIS gene results · 12 December 2026")
    add(f"**{len(revisions)} proposals · {status}.** No default or force-list edits in these proposals. "
        "The live games predate the changes. [Open the interactive report](index.html) or [look up a gene](data/genes.html).")
    if ("frames","screen") in values:
        v=values["frames","screen"]
        with (DATA/"seat-changes.csv").open() as f:
            on=next(r for r in csv.DictReader(f) if r["trial"]=="frames" and r["state"]=="on")
        cpu=get(EXP/"frames"/"screen.json")["metrics"]["relative_cpu_turn_pct"]
        with (DATA/"splits.csv").open() as f:
            slices=[r for r in csv.DictReader(f) if r["trial"]=="frames"]
        require(len(slices)==5 and all(r["change_pp"] for r in slices),"missing turn splits")
        a,b,c,d,e=[signed(float(r["change_pp"])) for r in slices]
        add(f"**Strongest result.** Finishing the turn after the opening volley raised wins from "
            f"{on['wins_before']} to {on['wins_after']} in the same {on['seats']} enabled seats "
            f"({signed(float(on['delta_pp']))} percentage points, paired 95% interval "
            f"{signed(float(on['low95']))} to {signed(float(on['high95']))}). "
            f"Across all six players, CPU time per turn changed by {format_change(cpu)}%. "
            "The games took different paths. [Raw seat results](data/seat-changes.csv)")
        add(f"{v['informative']} of {v['games']} maps had both enabled and disabled seats. "
            f"On those maps, the repair improved the win gap between enabled "
            f"and disabled seats by {signed(float(v['delta']))} percentage points "
            f"(95% interval {signed(float(v['low95']))} to {signed(float(v['high95']))}). "
            f"Of 40 changed winners, 15 moved to enabled seats and 3 moved away. The gap went from "
            f"{signed(float(v['before_pp']))} to {signed(float(v['after_pp']))} "
            f"(95% interval for the revised gap {signed(float(v['after_low95']))} to {signed(float(v['after_high95']))}). "
            "The latter estimate alone is too uncertain "
            "to justify turning the gene on by default. The Firaxis adapter uses a separate execution path.")
        add(f"On the first and second 48 maps, the estimated improvements were {a} and {b} points. "
            f"With all victories open, Diplomatic disabled, and both Diplomatic and Religious disabled they were "
            f"{c}, {d} and {e} points. These [descriptive checks](data/splits.csv) reuse the 96 maps. "
            "The comparison still needs independent seeds to measure how well it generalizes.")
    history=get(DATA/"summary.json")
    first=get(DATA/"confirmation.json")
    last=get(DATA/"repeat.json")
    newest=get(DATA/"third.json")
    require(history["games"]+first["games"]+last["games"]+newest["games"]==newest["games_total"],
            "different releases in the summary")
    flags=history["positive"]+history["negative"]
    add("## Which genes to prioritize")
    add(f"The {history['batches']+3} historical tournament reports cover **{newest['games_total']:,} games**. Of the "
        f"{flags} win signals in the first {history['batches']} reports, {last['matching_both']} kept the same direction "
        f"and {len(last['passing_both'])} passed the statistical correction in the next two reports. "
        "The three repeated negative results led to the turn, Builder and Culture changes below. "
        "[All original signals](data/both-checks.csv) · [Explore all versions](data/genes.html)")
    add(f"The [third check](data/third.csv) added {newest['games']:,} games with a separate seed range. "
        f"Across all three follow-ups, {newest['matching_three']} of {flags} signals kept their direction "
        f"and {len(newest['passing_three'])} passed all three corrected tests. The old turn and Builder rules "
        "again had large negative estimates. The Culture card signal was weaker and missed the third threshold. "
        "All reports used player code from before these changes.")
    add("The strongest positive signal, `lane-delegates-production-2`, was already selected. "
        "Its estimated win advantage was +6.85, +7.30, +6.92 and +6.39 percentage points across the four samples. "
        "The original defaults already selected a version of every positively flagged family and no negatively flagged family. "
        "The [same pattern](data/third-coverage.csv) held with the 350 defaults selected in #7152. "
        "A forced live configuration may make different selections.")
    add("All six negative signals on the original common force list stayed negative in the three follow-ups. "
        "Only the old Theater v2 in the second check and the old Neighborhood rule in the third passed a "
        "corrected test. The old Neighborhood estimate in the third check was −1.36 points (SE 0.36). "
        "The revised rules need their own comparisons.")
    add("Of 1,219 variable genes at #7152, 1,214 had standard estimates. "
        "[Five had small samples only](data/genes.html?scope=recentGaps). Three of those were on the live force list. "
        "They received assignments in the [clean 12-map pilot](experiments/publication/estimates.csv). "
        "The other two were each assigned in six games with five simulator rivals. "
        "An assignment can go unused during play.")
    add("## What the tests established")
    add("- **Turn execution.** The strongest historical negative signal came from the refusal-only player. "
        "In four diagnostic games the old player ended its turn after 198 of 200 opening volleys with more orders planned. "
        "Its discarded plans contained 246 production orders. The revised player stopped early in 0 of 202 cases. "
        "[Diagnostic](experiments/frames/diagnostic.json)\n"
        "- **Builder safety.** On identical boards the strict retreat rule had dropped 41 safe last jobs. "
        "The change restored all 41 under the opt-in rule. The separate Barbarian rule added one Mine order on 47 saved live turns. "
        "The host can still refuse an order after the Builder gives up its retreat. "
        "[Builder comparison](experiments/charge/diagnostic.json)\n"
        "- **Culture cards.** On four matched maps, the two cards occupied 217 turns with the creator funded but blocked by slots. "
        "That fell to 38. Combined Writer and Artist recruits went from 137 to 140. "
        "[Card observations](experiments/cards/diagnostic.json)")
    amphitheater=EXP/"culture"/"culture"/"revised-summary.json"
    if amphitheater.exists() or not preview:
        data=get(amphitheater)
        c,h,d=(data[k] for k in ("complete","remaining10","deity"))
        require(c["games"]==24 and h["games"]==10 and d["paired_wins"]=={"(False, False)":12},
                "unexpected Culture outcome")
        add(f"**Amphitheaters.** Moving a Builder job to another city changed {len(c['changed'])} of 24 all-Culture "
            f"maps. Average turn-150 Tourism changed by {signed(c['metrics']['150.tourism']['delta'])}. "
            f"On the last ten maps, only one changed. Tourism rose {h['metrics']['150.tourism']['delta']:.2f} "
            "but the player making the first different decision lost a game it had won. The measured Culture seat "
            "won 0 of 12 against a mixed field on each build. Two saved live replays displaced both planned Builder "
            "jobs and dropped one order. [What caused the differences](experiments/culture/ATTRIBUTION.md)")
    speed=EXP/"unit"/"speed.json"
    if speed.exists() or not preview:
        timings=get(speed)
        change=timings["cpu_turn_geometric_pct"]
        instructions=timings["instructions_geometric_pct"]
        add(f"**Unit preservation.** Across {timings['pairs']} interleaved pairs, gameplay agreed for all "
            f"{timings['matching_seats']} seats. The geometric mean change in CPU per turn was {format_change(change)}% "
            f"and retired instructions changed by {signed(instructions['delta'])}%. "
            f"The gene was active on {timings['enabled_seats']} seats and is off by default. Peak memory rose "
            f"{timings['peak_bytes_geometric_pct']['delta']:.3f}% on this host. "
            "[Per-game timing](experiments/unit/speed.csv)")
    if (EXP/"performance"/"7108"/"summary.txt").exists() or not preview:
        add("**Battle solver.** Four game pairs with the solver enabled in every seat matched on every gameplay field. "
            "Across 708 turns per build the revised player used 2.47% less total CPU and retired 2.28% fewer instructions. "
            "These costs apply to separate experiments and cannot be added together. "
            "[Full games](experiments/performance/7108/summary.txt) · [112 controlled scenarios](experiments/performance/7108/fixture/summary.txt)")
    add("## Prince self-play")
    add("Each comparison changes one rule on two frozen builds. The figures show the difference between enabled and disabled "
        "seats within a map, in percentage points. The last column is the change in that difference with a paired 95% bootstrap "
        "interval. A positive change favors the revision. Uniform draws carry no weight.")
    rows=["| Revision | Maps | Mixed | Changed winner | Before | After | Change [95% interval] |",
          "|---|---:|---:|---:|---:|---:|---:|"]
    for k in NAMES:
        if (k,"screen") not in values:
            continue
        r=get(EXP/k/"screen.json")
        m=r["metrics"]["win_pp"]
        rows.append(f"| {label(k,'screen')} | {r['games']} | {m['informative']} | {r['winner_changed']} | "
                    f"{signed(m['control'])} | {signed(m['candidate'])} | {format_change(m)} |")
    if len(rows)>2:
        add("\n".join(rows))
    if ("charge-holdout","screen") in values:
        v=values["charge-holdout","screen"]
        add(f"The strict Builder test transferred two wins to enabled seats and four away. The repeat on fresh maps "
            f"transferred three to them and two away, changing the contrast by {signed(float(v['delta']))} points. "
            "The condition for withholding was a second drop. Civilian losses changed by −0.05 and −0.38 in the two tests, "
            "with both intervals spanning zero. The changes in score share and idle share reversed direction. "
            "Keep the last-job fix and leave strict safety off. The Barbarian-only test uses another flag and separate maps. "
            "Its win gap was unchanged. Its estimated advantage in civilian losses fell from 0.28 to 0.11 per seat "
            "(change in the loss contrast +0.18, 95% interval −0.51 to +0.85). "
            "[Builder follow-up plan](reproduce/charge-followup-plan.txt)")
    add("A new winner on the same side makes no difference to the win estimate. Small trials can miss infrequent triggers. "
        "A zero-width interval can mean no changed win contrast. Intervals here are exploratory and do not adjust for the "
        "number of comparisons. [Map-level results](data/seeds.csv) · [Precision and single-map sensitivity](data/precision.csv)")
    add("## Science races")
    rows=["| Revision | Maps | Wins before → after | Gained / lost | Δ Spaceport | Δ landing [95% interval] |",
          "|---|---:|---:|---:|---:|---:|"]
    for k in ("theater","theater-holdout","housing"):
        if (k,"race") not in values:
            continue
        r=get(EXP/k/"race.json")
        m=r["metrics"]
        p=values[k,"race"]
        n=r["games"]
        wins=[round(n*m["win"][key]) for key in ("control","candidate")]
        rows.append(f"| {label(k,'race')} | {n} | {wins[0]} → {wins[1]} | {p['gained_wins']} / {p['lost_wins']} | "
                    f"{signed(m['spaceport']['delta'])} | {format_change(m['restricted_landing'])} |")
    add("\n".join(rows))
    add("Earlier is better for Spaceports and landings. We assign turn 251 to misses. Play can continue after a rival wins. "
        "Only the first result counts toward wins. We chose first-result wins as the primary follow-up measure after seeing "
        "the first Theater comparison. [Original follow-up plan](reproduce/theater-holdout-plan.txt)")
    if ("theater-holdout","race") in values:
        v=get(EXP/"theater-holdout"/"race.json")["metrics"]
        add(f"**Withhold the Theater change.** On the 96 new maps, production on turn 150 rose "
            f"{format_change(v['production150'])} and Science rose {format_change(v['science150'])}. "
            "But first wins declined in both samples. In the follow-up, four wins were gained and five lost. "
            f"Spaceport timing changed by {format_change(v['spaceport'])} turns, and one fewer expedition landed. "
            "The average finish was slightly earlier when play continued. Its interval includes slower finishes. "
            "The results leave a win benefit uncertain. On seed 812121024 Russia won despite arriving 13 turns later. "
            "On 812121075 Rome lost despite arriving two turns sooner. Rival timing matters.")
    add("With Diplomatic and Religious victories disabled, the live Science seat won **1 of 51**. The first simulated control "
        "won **9 of 64**. The median turn-100 city counts were six versus eight live and eight versus five in simulation, "
        "comparing CIVVIS to its strongest known Science rival. Of 42 live losses to Science, 21 ended without a finished "
        "Spaceport. These differences limit what simulator gains can establish about Firaxis games. "
        "[Match settings](data/field-check.csv) · [First-result counts](data/race-progress.csv)")
    add("## Housing follow-up")
    add("The 24 Prince pairs and 32 Science pairs tested the first timing rule. The later version leaves priority "
        "alone for replacement districts and Public Transport, which can change food supply. One map accounted "
        "for the entire decline in the original Prince win contrast. We selected that case for diagnosis. "
        "[Follow-up design](reproduce/housing-food-plan.txt)")
    file=EXP/"housing-followup"/"summary.json"
    if file.exists() or not preview:
        result=get(file)
        game=result["selected_map"]
        add(f"The control, first rule and revised rule produced these winners on {game['seed']} in order "
            f"— {game['control_winner']}, {game['pilot_winner']}, {game['candidate_winner']}. "
            f"The update changed {result['orders_changed_since_pilot']} of 54 archived turns relative to the first rule. "
            "The selected maps cannot estimate the updated win effect. "
            "[All five maps](experiments/housing-followup/maps.csv) · [Order comparisons](experiments/housing-followup/orders.csv)")
    file=EXP/"housing-followup"/"regression.json"
    if file.exists() or not preview:
        r=get(file)
        rest=r["rest"]["pilot_to_update"]
        base=r["all"]["control_to_update"]
        add(f"The narrower rule at `{r['revisions']['candidate'][:10]}` reproduced all "
            f"{r['overlap_seats_per_build']} seat records in the five-map check. "
            f"On the remaining {r['rest']['games']} maps the revision changed gameplay on {rest['changed']} "
            f"and winners on {rest['winners_changed']} relative to the first rule. Across all {r['all']['games']} "
            f"maps relative to the control, {base['transfers_on']} wins moved to enabled seats and "
            f"{base['transfers_off']} moved away. All seeds had been seen. "
            "The last edit to #7085 concerns games that continue after the result and was tested separately. "
            "[Regression plan](reproduce/housing-regression-plan.txt) · "
            "[Map results](experiments/housing-followup/regression.csv)")
    add("## Integration decisions")
    if all(r["checked_at"] for r in revisions):
        start,end=[op(r["checked_at"] for r in revisions)[11:16] for op in (min,max)]
        when=f"at {end}" if start==end else f"between {start} and {end}"
        add(f"Pull request status was checked {when} UTC on 12 December. "
            "The [hosted timings](COSTS.md) cover the reviewed branches. "
            "The [post-merge checks](data/main-checks.json) identify the exact squash commits. "
            "An operator halt was active during the handoff check. The spectator reported "
            "`cdc8080ed5`, which predates these changes. Live performance remains unverified.")
    rows=["| Proposal | Status | Evidence and decision |","|---|---|---|"]
    for r in revisions:
        pr=r["pr"]
        state=r["status"].replace("closed","withheld")
        if r["status"] in ("ready","draft"):
            state="open · "+r["status"]+" · cargo-test "+r["cargo_test"].replace("_"," ")
        if r["merge"]:
            state+=f" `{r['merge'][:10]}`"
        rows.append(f"| [#{pr}](https://civvis.ai/github/pull/{pr}) · {r['change']} | {state} | {r['disposition']} |")
    add("\n".join(rows))
    add("[Local validation](data/validation.csv) · [Hosted checks](data/hosted.json) · "
        "[Review patches](review/sources.csv) · [Rerun a trial](README.md)")
    return "\n\n".join(narrative)+"\n"


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--preview",action="store_true")
    (ROOT/"FINDINGS.md").write_text(assemble(p.parse_args().preview))
