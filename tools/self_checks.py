#!/usr/bin/env python3
"""Probe: which unit tests fail when a few of the default rules are others."""
import os, random, re, subprocess, sys, time
from pathlib import Path
ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))
GENES = ROOT / "src/ai/advanced/genes.rs"
kept = GENES.read_text()
def block(name):
    found = re.search(r"pub\(super\) const " + name + r": [^=]*= &\[\n(.*?)\n\];", kept, re.S)
    return found, [m for m in re.findall(r'^    \(?"([a-z0-9-]+)"', found[1], re.M)]
where, on = block("DEPLOYMENT_GENOME")
never = set(block("OPERATOR_DEFAULT_OFF")[1]) | set(on)
off = [tag for tag in block("BATCH_COLUMNS")[1] if tag not in never]
always = set(block("OPERATOR_DEFAULT_ON")[1])
print("PROBE", len(on), "on,", len(off), "that could be", flush=True)
if __name__ == "__main__" and "--dry" not in sys.argv:
    import ci_peak_memory; ci_peak_memory.add_swap()
FAILED = {5: (['luxury-buy-asks', 'racer-spies-search-for-the-pad', 'statue-city-starts-the-routes', 'science-denounce-names-the-leader', 'air-fire-counts-on-the-city', 'city-campaign-2', 'nearly-built-keeps-its-queue', 'religion-seat-second-city-first', 'adaptive-and-diplomat-monuments', 'diplo-wonder-takes-the-chops', 'stacked-soldiers-step-apart', 'boost-first-research', 'trade-growth-to-district', 'immortal-skips-the-prophet-race', 'band-bank-bars-people-under-fire'], ['guns-stay-out-of-reach-3', 'come-ashore', 'staged-siege-keeps-its-breakers', 'luxury-asks-twice-a-week', 'falling-city-calls-the-takers', 'launcher-war-serves-every-lane', 'culture-core-ends-expansion', 'domination-specializes-earlier', 'settler-pump-leans-on-production', 'research-parks-at-boost-line', 'safe-capital-yields-the-falling-city', 'declaration-needs-a-capture', 'campaign-weighs-the-tourism-leader', 'besieged-capital-holds-the-chest', 'tribute-warms-the-neighbour']), 9: (['generals-lead-the-army', 'science-denounce-names-the-leader', 'napoleon-keeps-one-line', 'gun-queues-behind-the-column', 'early-route-feeds-production', 'unfriendly-soldiers-make-a-neighbour', 'domination-seat-appoints-pingala-first', 'air-surge-holds-its-queue', 'statue-city-starts-the-routes', 'tribute-buys-the-friendship', 'war-defense-spends-the-runway', 'army-target-weighs-enemy', 'settler-founds-under-raiders', 'siege-at-the-walls-dies-first', 'culture-keeps-pingala-home'], ['sweden-builds-open-air-museums', 'faith-war-at-match-point-2', 'breach-counts-nearby-guns', 'culture-seat-drama-before-government', 'science-denial-trains-spies', 'strategic-deposit-prey', 'statue-road-takes-celestial-navigation', 'battle-planner', 'space-people-call-the-projects', 'founder-spreads-only-its-faith', 'stalled-expansion-hands-over-the-lane', 'board-ignores-the-faith-war', 'anvil', 'russia-settles-the-tundra', 'outgrown-hold-lets-the-first-campus-through'])}
for turn in (5, 9):
    draw = random.Random(20261229 + turn)
    out = draw.sample([tag for tag in on if tag not in always], 6 if turn < 4 else 15); more = draw.sample(off, 6 if turn < 4 else 15)
    if turn in FAILED: out, more = FAILED[turn]
    table = sorted((set(on) - set(out)) | set(more))
    GENES.write_text(kept[:where.start(1)] + "\n".join(f'    "{tag}",' for tag in table) + kept[where.end(1):])
    print("PROBE flip", turn, "off:", ", ".join(out), "| on:", ", ".join(more), flush=True)
    if "--dry" in sys.argv: continue
    began = time.monotonic()
    done = subprocess.run(["python3", "tools/harness_share.py", "--only", "src/ai/advanced/a_race_each/tests.rs", "src/ai/advanced/opening_escort_stays_with_the_settler/tests.rs", "--", "cargo", "test", "--profile", "ci", "--locked", "--lib", "--no-fail-fast"],
                          cwd=ROOT, capture_output=True, text=True,
                          env={**os.environ, "CARGO_INCREMENTAL": "0", "CARGO_PROFILE_CI_LTO": "off", "CARGO_PROFILE_CI_OPT_LEVEL": "1",
                               "RUSTC_WORKSPACE_WRAPPER": str(ROOT / "tools/rustc_threads.sh"), "CIVVIS_SHORT_PASSES": "1"})
    text = re.sub(r"\x1b\[[0-9;]*m", "", done.stdout + "\n" + done.stderr)
    for line in re.findall(r"^test result:.*|^share.*|^.*: built in.*|^error(?:\[|:).*", text, re.M)[:6]: print("PROBE  ", turn, line[:200], flush=True)
    for name in sorted(set(re.findall(r"^test (\S+) \.\.\. FAILED", text, re.M))):
        said = re.search(r"---- " + re.escape(name) + r" stdout ----\n(.*?)(?=\n---- |\nfailures:)", text, re.S)
        why = re.sub(r"\s+", " ", said[1]).strip() if said else ""
        print("PROBE   FAIL", turn, name, "|", why[:420], flush=True)
    print("PROBE  ", turn, f"{time.monotonic() - began:.0f} s", flush=True)
GENES.write_text(kept)
