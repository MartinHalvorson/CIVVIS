from pathlib import Path
import os,json,sys
l=Path(os.environ['LAB']);files=['early-scout','sci-timing']+sys.argv[1:]
def load(f):return json.loads((l/f).read_text())
def make_table(f):
 s=load(f+'.paired.json');m=load(f+'/manifest.json');assert s['build'].startswith('5edb512d6e') and s['seat_bonus']==2
 first=next(iter(s['by_tag'].values()))
 n=m['games'];assert n==first['n']
 msg=[f"### {n} maps from seed {m['start_seed']}",'',f"The same baseline won {first['base_wins']} of {n} maps. Each comparison uses the same seats and five rivals on the same maps.",'', '| Change to the live Science list | Wins | Gained / lost | Win change (pp ± SE) | Production | Science | Cities lost |', '|---|---:|---:|---:|---:|---:|---:|']
 for tag,b in s['by_tag'].items():
  assert b['n']==n and b['base_wins']==first['base_wins'] and b['added']+b['removed']==[tag]
  verb='Add' if b['added'] else 'Remove';w=b['win_pp'];fl=b['flips']
  msg.append(f"| {verb} `{tag}` | {b['arm_wins']} | {fl['gains']} / {fl['losses']} | {w['mean']:+.1f} ± {w['se']:.1f} | {b['production_100']['mean']:+.1f} | {b['science_100']['mean']:+.1f} | {b['cities_lost_100']['mean']:+.2f} |")
 return '\n'.join(msg)
text="""## Tests against five simulated Deity rivals

The first tests ask which decisions deserve further study. They run at `5edb512d6e` on the `rhai-5-live-science` profile, with a Science target and Diplomatic victory disabled. The seat gets the profile's level 2 bonus. This produces enough wins to compare choices. The live seat plays without that advantage. All simulations use the 280 rival victory pace.

Each row changes one rule on the live Science list of 647. Changes below are relative to that list, so removing a rule reverses the comparison in an ON-minus-OFF report. A gain is a baseline loss that becomes a win. A loss is a win that goes away. Standard errors use the sample standard deviation of those paired differences divided by the square root of the map count. The last three columns show mean differences by turn 100. The rows share baselines. Searching several choices can give large apparent effects by chance.

For each table, take `N` and `SEED` from the heading. Set `TAGS` to its comma-separated rule names and `DIR` to an empty directory.

```sh
python3 tools/deity_gene_screen.py run --hosted --mode paired \\
    --profile rhai-5-live-science --baseline-genome live-science \\
    --games "$N" --start-seed "$SEED" --genes "$TAGS" --work-dir "$DIR"
```

"""
text+='\n\n'.join(make_table(f) for f in files)
text+='''

The Monument test illustrates the cost of dropping early Culture. Removing the existing Science preference lost 18 wins and gained six. Rival Science wins rose from 31 to 41. Rushing both the Campus and Library past other claims also gave up production, even on the assisted seat. Neither test suggests that every city should start the same building. Only one of 72 recorded games changed when Magnus stopped following Settlers. That test says little about Magnus elsewhere.
'''
(l/'scouting.md').write_text(text)
