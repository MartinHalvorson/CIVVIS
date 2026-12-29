"""Build the small, comparable two-block table. Report the proposed change relative to the installed rules."""
from pathlib import Path
import os,json,re,math,sys
l=Path(os.environ['LAB'])
def read(p):return json.loads((l/p).read_text())
def show(x,k,places=2):
 d=x[k]
 return f"{d['mean']:+.{places}f} ± {d['se']:.{places}f}"
all_rows=[];seen=set();meta=[]
for n in (sys.argv[1:] or ['feud-whole','feud-science','iz-whole','iz-science']):
 m=read(n+'/manifest.json');d=read(n+'.paired.json');text=(l/(n+'.md')).read_text()
 assert len(d['blocks'])==1
 tag,x=next(iter(d['by_tag'].items()));b,c=d['blocks'][tag]
 assert len(m['confirm_runs'])==2 and x['n']==b['n']+c['n'] and b['n']==c['n'] and b['n']>=150
 assert x['added']+x['removed']==[tag]
 assert sum(r['arm_wins'] for r in (b,c))==x['arm_wins']
 assert sum(r['base_wins'] for r in (b,c))==x['base_wins']
 gain,loss=(x['flips'][k] for k in ('gains','losses'))
 assert gain-loss==x['arm_wins']-x['base_wins']
 assert math.isclose(100*(gain-loss)/x['n'],x['win_pp']['mean'],abs_tol=1e-8)
 assert math.isclose(100*math.sqrt(((gain+loss)-(gain-loss)**2/x['n'])/(x['n']*(x['n']-1))),x['win_pp']['se'])
 status=re.search(r'Per-block confirmation \(`([^`]+)`',text)[1]
 blocks=[int(q) for q in re.findall(r'^\| [01] \| `\d+\.\.\d+` \| (\d+)/',text,re.M)]
 assert len(blocks)==2
 for q in m['confirm_runs']:
  maps=set(range(q['start_seed'],q['start_seed']+q['games']));assert not seen&maps;seen.update(maps)
 direction='Add' if x['added'] else 'Remove'
 sha={'armed':'e70964e73e','spy':'e70964e73e','iz':'5edb512d6e','feud':'e1489a49eb','monument':'e70964e73e'}[n.split('-')[0]] if n!='iz-check' else 'e70964e73e'
 assert d['build'].startswith(sha)
 label={'outgunned-seat-opens-armed':'Armed opening','science-seat-monuments':'Monuments','science-denial-trains-spies':'Spy training','industrial-zone-claims-the-producer-queue':'IZ queue','science-feudalism-for-builders':'Feudalism'}.get(tag,tag)
 if n=='iz-check':label+=' repeat'
 profile=m['profile'].removeprefix('rhai-5-live-')
 assert (profile=='science')==(d['seat_bonus']==2)
 assert x['log_cpu_secs_per_turn_pct']['n']==x['n'] and x['log_secs_per_turn_pct']['n']==x['n']
 a=f"{direction} {label}, {profile}"
 def wins(r):return f"{r['base_wins']} → {r['arm_wins']}"
 all_rows.append(f"| {a} | {b['n']} | {wins(b)} | {wins(c)} | {gain} / {loss} | {show(x,'win_pp')} | `{status}` |")
 meta.append(f"| {a} | {m['start_seed']} | {sum(blocks)} | {show(x,'production_100')} | {show(x,'science_100')} | {show(x,'log_cpu_secs_per_turn_pct')} | {show(x,'log_secs_per_turn_pct')} |")
print(*all_rows,sep='\n')
report='''## Fresh maps in two blocks

The first two changes are adding `science-feudalism-for-builders` at `e1489a49eb` and removing `industrial-zone-claims-the-producer-queue` at `5edb512d6e`. The latter asks whether tying up the best production city for an Industrial Zone repays the time. `whole` uses the common rules without a seat bonus and assigns a mix of targets with all victories open. `science` uses the Science rules and the same level 2 seat bonus as in the exploratory tests. In both profiles the five opponents play the calibrated RHAI v5 simulation.

The arrows go from baseline to proposed change within each block. The change in win rate and its paired standard error pool the two blocks of that row. The status comes directly from the screening tool, which reports the rule on minus off and also looks at survival, early losses and relative score. Read the opposite direction for a removal. A shift in one block does not establish a gain.

| Change, profile | Maps per block | First wins | Second wins | Gained / lost | Win change (pp ± SE) | Status |
|---|---:|---:|---:|---:|---:|---|
'''+ '\n'.join(all_rows)+'''

The next table uses the screen's count of pairs where its measured outcomes changed. A different order alone need not reach those outcomes. Production and Science are paired differences at turn 100. Timing is the mean of 100 times the natural log of the per-turn ratio for the same seed, with a paired standard error. A positive value means more time. These are costs of playing the resulting games on shared runners, which can differ in game state and workload.

| Change, profile | First seed | Changed pairs | Production | Science | CPU per turn (log %) | Elapsed per turn (log %) |
|---|---:|---:|---:|---:|---:|---:|
'''+ '\n'.join(meta)+'''

To reproduce a row, use the stated revision, set `PROFILE` to the suffix in that row and `GENOME` to `live` for whole or `live-science` for Science. Set `TAG` to the full name above, `N` to maps per block, `SEED` to the first seed and `DIR` to an empty directory.

```sh
python3 tools/deity_gene_screen.py run --hosted --mode paired \\
    --profile "rhai-5-live-$PROFILE" --baseline-genome "$GENOME" \\
    --genes "$TAG" --games "$N" --start-seed "$SEED" \\
    --confirm-blocks 2 --block-stride 100000 --work-dir "$DIR"
```
'''
if any('Spy training' in r for r in all_rows):
 report=report.replace('time. `whole`','time. Another comparison adds `science-denial-trains-spies` at `e70964e73e`. Since #12284 a seat can already train a Spy in response to a visible space race. This test asks whether to build Spies earlier. `whole`')
if 'armed-whole' in sys.argv:
 report=report.replace(' `whole` uses',' At the same revision, remove `outgunned-seat-opens-armed` to measure the combined Archer and Oligarchy preference. This run predates the Maya and Nubia edits. `whole` uses',1)
if 'iz-check' in sys.argv:
 report=report.replace(' `whole` uses',' The IZ repeat uses the newer `e70964e73e` revision for an independent test by opening strength. `whole` uses',1)
if 'monument-check' in sys.argv:
 report=report.replace(' `whole` uses',' The Monuments comparison removes `science-seat-monuments` at `e70964e73e`. `whole` uses',1)
(l/'confirmations.md').write_text(report)
