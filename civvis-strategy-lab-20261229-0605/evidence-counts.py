"""Recheck all finished primary comparisons. Exclude repeated replays and diagnostic variants."""
from pairs import LAB,digest
from collections import defaultdict
from pathlib import Path
import json,sys
def read(p):return json.loads(p.read_text())
seen=defaultdict(set);results=[];archives={}
for raw in sorted(LAB.glob('*.paired.json')):
 data=read(raw);name=data['label'];root=LAB/name;m=read(root/'manifest.json')
 assert name+'.paired.json'==raw.name
 n=0;tags=list(data['by_tag'])
 for b in m.get('confirm_runs',[m]):
  for s in range(b['start_seed'],b['start_seed']+b['games']):
   assert name not in seen[s]
   seen[s].add(name)
  n+=b['games']
  assert len(b['arms'])==len(tags)
  for a in [b['baseline_jsonl']]+[r['jsonl'] for r in b['arms']]:
   path=Path(a)
   if '--fast' not in sys.argv:assert digest(path)==data['hashes'][path.name],a
 for tag,report in data['by_tag'].items():
  assert report['n']==n and report['base_wins']+report['flips']['gains']-report['flips']['losses']==report['arm_wins']
 assert len(data['hashes'])==(len(tags)+1)*len(m.get('confirm_runs',[m]))
 results.append(dict(name=name,arms=len(tags),maps=n,pairs=n*len(tags),games=n*(len(tags)+1),comparisons='rules',proof=digest(raw),baseline=digest(root/'genome_baseline.txt'),source=data['build'],profile=data['profile']))
for path in sorted(LAB.glob('*/results.json')):
 root=path.parent;name=root.name
 if not (root/'proof.json').exists():continue
 m=read(root/'manifest.json');d=read(path);n=m['n'];proof=read(root/'proof.json')
 assert len(proof)==n and d['proof_hash']==digest(root/'proof.json')
 assert {x['seed'] for x in proof}==set(range(m['start'],m['start']+n))
 assert sum(x['win'][1]-x['win'][0] for x in proof)==d['arm_wins']-d['base_wins']
 assert len(list(root.glob('*.sha256')))==n//8
 if '--fast' not in sys.argv:
  for seal in root.glob('*.sha256'):assert digest(seal.with_suffix('.jsonl'))==seal.read_text().strip()
 for g in proof:seen[g['seed']].add(name)
 results.append(dict(name=name,arms=1,maps=n,pairs=n,games=n*2,comparisons='source',proof=digest(path),baseline=digest(root/'genome.txt'),source=m['source_revision'],profile=m['profile']))
dup={s:sorted(names) for s,names in seen.items() if len(names)>1}; assert all((set(q)=={'feudal-unassisted','feudal-pilot'} or (set(q)=={'monument-check','monument-isolated'} and (1868700000<=s<1868700300 or 1868800000<=s<1868800300))) for s,q in dup.items()),list(dup.items())[:3]
totals=dict(baseline_maps=sum(q['maps'] for q in results),distinct_seeds=len(seen),duplicated_seeds=len(dup),recorded_games=sum(q['games'] for q in results),paired_comparisons=sum(q['pairs'] for q in results))
print(totals,len(results),'completed results')
for k in ('rules','source'):
 items=[q for q in results if q['comparisons']==k]
 print(k,len(items),'experiments',sum(q['games'] for q in items),'games',sum(q['pairs'] for q in items),'pairs')
if '--fast' not in sys.argv:
 (LAB/'verified-primary.json').write_text(json.dumps(dict(totals=totals,results=results,dup=dup),indent=1)+'\n')
