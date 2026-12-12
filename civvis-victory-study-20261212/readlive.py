import os, pathlib, json, sys
from collections import Counter,defaultdict
import live_status as ls
from pathlib import Path
d=Path(os.environ["D"]); ref=os.environ["L"]
repo=Path.cwd()
def read():
 rows=ls.parse_rows(ls.show(repo,ref,"results.jsonl").decode())
 games=[g for g in ls.games(rows) if ls.benchmark_setup(g["row"]) and ls.lane_name(g["row"]) in ["science","culture"]]
 paths={f'runs/{ls.last_segment(g)["tag"]}/summary.json':g for g in games}
 print(len(paths))
 found=set()
 (d/"live").mkdir(exist_ok=True)
 for p,b in ls.tree_blobs(repo,ref,list(paths)):
  (d/"live"/p.split('/')[1]).write_bytes(b); found.add(p)
 print(len(found),"read",len(paths)-len(found),"missing")
 (d/"rows.json").write_text(json.dumps(games))
def get():
 for g in sorted(json.loads((d/"rows.json").read_text()),key=lambda g:g["row"]["utc"]):
  p=d/"live"/ls.last_segment(g)["tag"]
  yield g["row"],json.loads(p.read_bytes()) if p.is_file() else {}
if __name__=="__main__":read()
