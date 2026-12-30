"""Strict pairing. Inputs are OFF vs the live ON baseline. Output is ON minus OFF."""
import json,math,sys,collections,csv
from pathlib import Path
from pairs import process,LAB
rev=(LAB/'sim-revision').read_text().strip()
def exact(up,down):
 n=up+down
 return min(1,2*sum(math.comb(n,i) for i in range(min(up,down)+1))/(2**n))
def analyze(label):
 root=LAB/label;result=process(label)
 if label=='sim-unassisted':
  assert result['build']==(LAB/'unassisted-revision').read_text().strip()
  assert result['seat_bonus'] in (None,0)
 else:assert rev==result['build']
 h=[]
 for f in sorted(root.glob('block_*.jsonl')):
  with f.open()as file:
   for line in file:
    x=json.loads(line)
    if x.get('kind')!='header':continue
    assert x['build']['commit']==result['build'] and not x['build']['dirty']
    assert x['rival_chairs']==5
    assert (x['map'],x['width'],x['height'],x['players'],x['city_states'],x['turns'],x['speed'])==('continents',74,46,6,9,250,'online')
    if label!='sim-whole':
     assert x['target_mix']=='science' and set(x['victories'].split(','))==set('science,culture,religious,domination,score'.split(','))
    h.append(x)
 assert len(set(x['build']['binary_sha256'] for x in h))==1
 readback={k:v for k,v in h[0].items() if k not in ('genes','families','prior','contested_field_genes','batch')}
 (root/'readback.json').write_text(json.dumps(readback,indent=1))
 data={}
 for tag,r in result['by_tag'].items():
  assert r['n']==300 and r['removed']==[tag] and not r['added']
  def effect(r):
   g=r['flips']['losses'];l=r['flips']['gains']
   assert g-l==r['base_wins']-r['arm_wins']
   return dict(pairs=r['n'],on=r['base_wins'],off=r['arm_wins'],up=g,down=l,pp=-r['win_pp']['mean'],se=r['win_pp']['se'],p=exact(g,l),changed=r['changed'])
  d=effect(r)
  d['blocks']=[effect(q)for q in result['blocks'][tag]]
  for name,v in r.items():
   if not isinstance(v,dict)or 'mean' not in v or v['mean']==None:continue
   d[name]=dict(mean=-v['mean'],se=v['se'],n=v['n'])
  data[tag]=d
  print(tag,[(b['off'],b['on'])for b in d['blocks']],d['up'],d['down'],d['pp'],d['se'],d['p'])
 (root/'effects.json').write_text(json.dumps(data,indent=1))
 return data
if __name__=='__main__':
 for s in sys.argv[1:]:analyze(s)
