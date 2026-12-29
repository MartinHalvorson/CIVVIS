"""Recorded self data only. Count actual Builder moves, not orders as completed actions."""
from pathlib import Path
import os,sys,json,collections as C,math,statistics as st,io,gzip
l=Path(os.environ['LAB']);rules=json.load(open('data/resources.json'))
def xy(z):return z['x'],z['y']
def dis(a,b,w):
 dx=a[0]-(a[1]>>1)-b[0]+(b[1]>>1);dy=a[1]-b[1]
 return min(max(abs(x),abs(dy),abs(x+dy)) for x in [dx,dx-w,dx+w])
def run(lines,tag):
 plots={};last={};frames=[];selfmoves=[];verdicts=[];builderids=set();records={}
 for line in lines:
  if not any(x in line for x in [b'"tiles"',b'"state"',b'"host_move"',b'"order_verified"',b'"order_refused"',b'"order_failed"']):continue
  d=json.loads(line);k=d.get('kind');t=d.get('turn')
  if k=='tiles':
   w=d['width']
   for q in d['plots']:
    pos=xy(q)
    if q.get('o')==0 and q.get('vis'):plots[pos]=q;last[pos]=t
    else:plots.pop(pos,None)
  if k=='host_move' and d.get('unit_kind')=='UNIT_BUILDER' and d.get('locally_visible'):selfmoves.append(d)
  if k.startswith('order_'):verdicts.append(d)
  if k!='state' or d.get('terminal_snapshot'):continue
  builders={u['id']:u for u in d['units'] if u['kind']=='UNIT_BUILDER'};builderids.update(builders)
  if frames and frames[-1]['turn']==t:continue
  own={c['id'] for c in d['cities']};deficit=sum(c['amenities']<c['amenities_needed'] for c in d['cities'])
  pills=[(p,q) for p,q in plots.items() if q.get('p') and q.get('im') and not q.get('flooded') and not q.get('submerged') and q.get('oc') in own]
  eligible=[]
  for pos,q in pills:
   cl=rules.get(q.get('r','')[9:].lower(),{}).get('class')
   if cl=='strategic' or cl=='luxury' and deficit:
    nearby={uid:(xy(u),u['build_charges'],u['moves'],dis(xy(u),pos,w)) for uid,u in builders.items() if dis(xy(u),pos,w)<=6}
    eligible.append([pos,q['r'],cl,last[pos],nearby])
    key=(pos,q['r']);records.setdefault(key,[]).append([t,nearby,last[pos]])
  frames.append(dict(turn=t,builders={uid:(xy(u),u['build_charges'],u['moves']) for uid,u in builders.items()},pillaged=len(pills),eligible=eligible))
 runs=[]
 for (pos,res),q in records.items():
  groups=[]
  for row in q:
   if not groups or groups[-1][-1][0]!=row[0]-1:groups.append([])
   groups[-1].append(row)
  for g in groups:
   days_with=[b[0] for b in g if b[1]]
   runs.append(dict(pos=pos,resource=res,start=g[0][0],end=g[-1][0],days=len(g),days_with=len(days_with),adjacent=sum(any(v[3]<=1 for v in b[1].values()) for b in g),seen=sum(b[0]==b[2] for b in g)))
 checks=C.Counter((d['kind'],d.get('verb'),d.get('reason')) for d in verdicts if d.get('subject',d.get('unit')) in builderids)
 moves={uid:[(q['turn'],(q['from_x'],q['from_y']),xy(q)) for q in selfmoves if q['unit']==uid] for uid in builderids}
 cycles=[];stays=0
 for uid,g in moves.items():
  for (t,p,r),(u,s,a) in zip(g,g[1:]):
   if r==s and p==a and p!=r and u-t in [0,1]:cycles.append((uid,t,u,p,r))
   if p==r:stays+=1
 return dict(tag=tag,runs=runs,checks=[[*k,v] for k,v in checks.items()],cycles=cycles,stays=stays,frames=frames,actions=sum(len(v) for v in moves.values()))
def save(lines,tag):
 out=run(lines,tag);(root/(tag+'.json')).write_text(json.dumps(out,separators=(',',':'))+'\n')
def summary():
 dist=[];counts=C.Counter();cycle=[];tot=0;covered=0
 for p in sorted(root.glob('*.json')):
  d=json.load(p.open());covered+=1;dist.extend([(r['days_with'],d['tag'],r) for r in d['runs']]);cycle.extend(d['cycles']);tot+=d['actions']
  counts.update({tuple(k):v for *k,v in d['checks']})
 print('games',covered,'resource streaks',len(dist),'streaks with a builder within six on at least five turns',sum(t>=5 for t,*_ in dist),'steps',tot,'immediate returns',len(cycle))
 for n,t,r in sorted(dist,reverse=True,key=lambda q:q[0])[:5]: print(t,n,r)
 print('outcomes',counts.most_common(8))
root=l/'repair-audit';root.mkdir(exist_ok=True)
if __name__=='__main__':
 for p in sorted((l/'replay').glob('*/events.jsonl')):
  if not (root/(p.parent.name+'.json')).exists():save(p.open('rb'),p.parent.name)
 if 'all' in sys.argv:
  from live_status import tree_blobs
  ref=(l/'start-revisions.txt').read_text().splitlines()[1]
  paths=['runs/'+p.stem+'/events.jsonl.gz' for p in (l/'turns').glob('*.json') if not (root/p.name).exists()]
  for name,b in tree_blobs(Path.cwd(),ref,paths):save(gzip.GzipFile(fileobj=io.BytesIO(b)),name.split('/')[1])
 summary()
