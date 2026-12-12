"""Compare reruns from the local binary cache with the original gameplay fields."""
import hashlib
import json
from pathlib import Path

from compare import except_fields, lines, require
from retest import TRIALS, UNIT
from study import write_csv

ROOT=Path(__file__).resolve().parent
OUTPUT=ROOT/"experiments"
REPLAY=OUTPUT/"replays"


def compare(group,seed,arm,original):
    replay=REPLAY/f"{group}-{arm}.jsonl.gz"
    identity=json.loads((REPLAY/f"{group}-builds.json").read_text())[arm]
    if group=="unit":
        trial,tool,omit=UNIT,"gene_screen",{"secs","cpu_secs"}
        expected=7
    else:
        trial,tool,omit=TRIALS["theater"],"science_race",{"secs"}
        expected=1
    commit=getattr(trial,arm)
    hashes=json.loads((ROOT/"data"/"builds.json").read_text())
    require(identity["commit"]==commit and identity["program"]==tool and
            identity["sha256"]==hashes[commit][tool],"unrecognized replay build")
    def normalized(path):
        return [except_fields(row,omit) for row in lines(path)
                if row.get("seed")==seed or row.get("kind")=="header"]
    earlier=normalized(original)
    again=normalized(replay)
    require(len(again)==expected and earlier==again,"replay mismatch for "+str(replay))
    encoded=json.dumps(earlier,sort_keys=True,separators=(",",":"),allow_nan=False)
    return dict(trial=group,seed=seed,arm=arm,source=commit,binary=identity["sha256"],
                records=expected,excluded_fields=" ".join(sorted(omit)),
                gameplay_sha256=hashlib.sha256(encoded.encode()).hexdigest())


def rows():
    for arm in ("control","candidate"):
        yield compare("theater",812120016,arm,OUTPUT/"theater"/f"race-{arm}.jsonl.gz")
        yield compare("unit",812160007,arm,OUTPUT/"unit"/f"unit-{arm}-812160007.jsonl.gz")


if __name__=="__main__":
    results=list(rows())
    write_csv(ROOT/"data"/"replays.csv",results)
    print("Matched",len(results),"reruns. Reused seeds are excluded from the trials.")
