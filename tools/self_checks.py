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
FAILED = {2: (['stall-waits-for-the-breach', 'doomed-capture-reads-the-host', 'duel-capital-calls-the-garrisons', 'settler-claims-ask-the-site-gate', 'unfriendly-soldiers-make-a-neighbour', 'saved-work-is-seen'], ['anvil', 'policy-deck-hysteresis', 'find-the-capital', 'breakers-match-the-walls', 'siege-is-progress-2', 'friendship-only-with-the-stronger']), 3: (['napoleon-turns-to-the-attack-with-care', 'space-denial-spies-from-rocketry', 'wanted-deposit-outruns-the-near-job', 'science-denial-spy-reads-the-leader', 'napoleon-leaves-no-intervals', 'housing-cap-builds-the-aqueduct'], ['stall-rebases-on-new-walls', 'war-bill-prices-the-tier-gap', 'napoleon-masses-before-the-walls', 'strike-reach', 'own-price-answers-the-deal', 'recorded-tactical-step'])}
for turn in (2, 3, 4, 5, 6, 7, 8, 9):
    draw = random.Random(20261229 + turn)
    out = draw.sample([tag for tag in on if tag not in always], 6 if turn < 4 else 15); more = draw.sample(off, 6 if turn < 4 else 15)
    if turn in FAILED: out, more = FAILED[turn]
    table = sorted((set(on) - set(out)) | set(more))
    GENES.write_text(kept[:where.start(1)] + "\n".join(f'    "{tag}",' for tag in table) + kept[where.end(1):])
    print("PROBE flip", turn, "off:", ", ".join(out), "| on:", ", ".join(more), flush=True)
    if "--dry" in sys.argv: continue
    began = time.monotonic()
    done = subprocess.run(["python3", "tools/harness_share.py", "--only", "src", "--", "cargo", "test", "--profile", "ci", "--locked", "--lib", "--no-fail-fast"],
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
