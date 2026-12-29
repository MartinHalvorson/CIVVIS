from pathlib import Path
import os,json,sys
l=Path(os.environ['LAB']);files=['early-scout','sci-timing']+sys.argv[1:]
def load(f):return json.loads((l/f).read_text())
def make_table(f):
 s=load(f+'.paired.json');m=load(f+'/manifest.json');sha='e70964e73e' if f in ('archer-scout','trade-scout') else '5edb512d6e';assert s['build'].startswith(sha) and m['profile'] in ('rhai-5-live-science','rhai-5-live-whole')
 sci=m['profile']=='rhai-5-live-science';assert (s['seat_bonus'] or 0)==(2 if sci else 0)
 map_name='Science' if sci else 'mixed'
 assert len(set((l/f/'genome_baseline.txt').read_text().split()))==(647 if sci else 635)
 first=next(iter(s['by_tag'].values()))
 n=m['games'];assert n==first['n']
 msg=[f"### {n} {map_name} maps from seed {m['start_seed']} on `{sha}`",'',f"The baseline won {first['base_wins']} of {n} maps. Each comparison uses the same seats and five rivals on the same maps.",'', '| Change to live rules | Changed | Wins | Gained / lost | Win change (pp ± SE) | Production | Science | Cities lost |', '|---|---:|---:|---:|---:|---:|---:|---:|']
 for tag,b in s['by_tag'].items():
  assert b['n']==n and b['base_wins']==first['base_wins'] and tag in b['added']+b['removed']
  a=next(x for x in m['arms'] if x['tag']==tag)
  assert set(b['added']+b['removed'])==set([tag]+a['replaced_siblings'])
  verb='Add' if b['added'] else 'Remove';w=b['win_pp'];fl=b['flips']
  if a['replaced_siblings']:
   assert b['added']==[tag] and len(b['removed'])==1
   verb='Replace `'+b['removed'][0]+'` with'
  msg.append(f"| {verb} `{tag}` | {b['changed']} | {b['arm_wins']} | {fl['gains']} / {fl['losses']} | {w['mean']:+.1f} ± {w['se']:.1f} | {b['production_100']['mean']:+.1f} | {b['science_100']['mean']:+.1f} | {b['cities_lost_100']['mean']:+.2f} |")
 samples={b[key]['n']for b in s['by_tag'].values()for key in ('production_100','science_100','cities_lost_100')}
 if samples != {n}:
  if f=='growth-scout':
   assert samples=={143}
   msg.extend(['','The baseline lost to Religion on turn 99 at seed `1865500082`. All 144 outcomes count. The three turn 100 columns have 143 matched observations.'])
  else:
   msg.extend(['',f'The three turn 100 columns include only pairs with both observations. Their sample sizes range from {min(samples)} to {max(samples)}.'])
 return '\n'.join(msg)
text="""## Tests against five simulated Deity rivals

The first tests ask which decisions deserve further study. The `rhai-5-live-science` profile targets Science with Diplomatic victory disabled. The seat gets the profile's level 2 bonus. This produces enough wins to compare choices. The live seat plays without that advantage. The mixed profile uses `rhai-5-live-whole` with all victories on and no seat bonus. Both profiles use the 280 rival victory pace.

Each row changes one rule or one version on the live Science list of 647 or the shared list of 635. Changes below are relative to that list, so removing a rule reverses the comparison in an ON-minus-OFF report. A gain is a baseline loss that becomes a win. A loss is a win that goes away. Standard errors use the sample standard deviation of those paired differences divided by the square root of the map count. Changed counts pairs that differ in at least one recorded game field after excluding time, genome and index. A recorded difference can occur without a win changing. The last three columns show mean differences by turn 100. The rows share baselines. Searching several choices can give large apparent effects by chance.

For each table, take `N` and `SEED` from the heading. For mixed maps set `PROFILE=rhai-5-live-whole` and `BASE=live`. For Science maps set `PROFILE=rhai-5-live-science` and `BASE=live-science`. Set `TAGS` to its comma-separated rule names and `DIR` to an empty directory.

```sh
python3 tools/deity_gene_screen.py run --hosted --mode paired \\
    --profile "$PROFILE" --baseline-genome "$BASE" \\
    --games "$N" --start-seed "$SEED" --genes "$TAGS" --work-dir "$DIR"
```

"""
text+='\n\n'.join(make_table(f) for f in files)
text+='''

The Monument test illustrates the cost of dropping early Culture. Removing the existing Science preference lost 18 wins and gained six. Rival Science wins rose from 31 to 41. Rushing both the Campus and Library past other claims also gave up production, even on the assisted seat. Neither test suggests that every city should start the same building. Only one of 72 recorded games changed when Magnus stopped following Settlers. That test says little about Magnus elsewhere.
'''
(l/'scouting.md').write_text(text)
