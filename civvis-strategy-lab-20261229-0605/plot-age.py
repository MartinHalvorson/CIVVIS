"""Independently check a receipt by its issuing frame, owner, purchase cost and assignments, plus later uses. Don't assume a substitute offer is valuable."""
from pairs import LAB,digest
from pathlib import Path
import sys,json,gzip,collections as C
def xy(q):return (q['x'],q['y'])
def load(p):return json.loads(p.read_text())
def plots(row):
 tag=row['tag'];p=Path(row['file']);assert row['source']==digest(p)
 q=load(LAB/'plots'/(tag+'.json'))
 originals={(a['t'],a['frame']):a for a in q['matched']if a['yields'] and a['t']<75 and a['observed']==10 and a['match']}
 def distance(a,b):
  x,y=a;l,m=b;dy=y-m
  return min((abs(dx)+abs(dy)+abs(dx+dy))//2 for n in (-74,0,74)for dx in [x-l-y//2+m//2+n])
 assessments={}
 if not originals:return []
 sweep=-1;board={};last={};received=C.Counter();workers={};districts={};old=None
 latest=max(t for t,f in originals)
 with gzip.open(p) as source:
  for line in source:
   b=json.loads(line);t=b.get('turn',0);f=b.get('frame',0)
   if t>latest+31:break
   k=b['kind']
   if k=='tiles':
    if not b.get('delta'):sweep=t
    for x in b['plots']:board[xy(x)]=x;last[xy(x)]=t
   elif k=='orders'and isinstance(b.get('by'),dict) and b.get('by',{}).get('buy_plot'):received[t,f]+=b['by']['buy_plot']
   elif k=='state':
    if b.get('terminal_snapshot'):continue
    cities=b['cities']
    workers.setdefault(t,set()).update(xy(x)for c in cities for x in c.get('worked',[]))
    districts.setdefault(t,set()).update(xy(x)for c in cities for x in c.get('districts',[]) if 'x'in x)
    if old:
     a=old['receipt'];v=board[tuple(a['at'])]
     old['verified']=(v.get('o')==0 and v.get('oc')==a['cid']and t==a['t']and b['gold']==a['stock']-a['price']and (t,f)==tuple(a['after'][:2]))
     old=None
    for m,o in assessments.items():
     a=o['receipt'];r=board[tuple(a['at'])]
     if r.get('im'):o.setdefault('improved',t)
     if a['feature'] and r.get('f')!=a['feature']:o.setdefault('feature_gone',t)
     if r.get('d') or r.get('wo'):o.setdefault('built',t)
     if r.get('o')!=0:o.setdefault('lost',t)
    if (t,f) not in originals:continue
    a=originals[t,f];place=tuple(a['at']);u=board[place]
    c,=[c for c in cities if c['id']==a['cid']];v=xy(c)
    options=[(c['id'],o['g']) for c in cities for o in c.get('plot_purchases',[])if xy(o)==place and o.get('g')]
    assert u.get('o')==-1 and (a['cid'],a['price']) in options and b['gold']==a['stock']
    used={xy(x)for c in cities for x in c.get('worked',[])}
    spare=[]
    for pos,w in board.items():
     if w.get('o')!=0 or w.get('oc')!=a['cid']or distance(v,pos)>3 or pos==v or pos in used:continue
     if last[pos]<sweep or not w.get('yl')or not w.get('vis') or any(w.get(z)for z in ('d','w','wo','i','p','np','flooded','submerged')):continue
     if not all(x>=y for x,y in zip(w['yl'],u['yl'])):continue
     others=sum(xy(k)!=v and distance(xy(k),pos)<=3 for k in cities)
     spare.append([pos,w['yl'],others])
    old=assessments[t,f]=dict(tag=tag,label=row['label'],receipt=a,offers=options,delta=a['price']-min(j for i,j in options),spare=spare,current=last[place]>=sweep,sweep=sweep,last_written=last[place])
 results=[]
 for (t,f),o in assessments.items():
  a=o['receipt'];pos=tuple(a['at']);o['order_count']=received[t,f];o['sample']=[h for h in range(t+1,t+31) if h in workers]
  o['assigned']=[h for h in o['sample']if pos in workers[h]]
  o['districted']=[h for h in o['sample']if pos in districts[h]]
  if o['assigned'][:len(a['worked'])]!=a['worked'] or not o.get('verified'):print('check',tag,t,f)
  results.append(o)
 return results
if __name__=='__main__':
 cases=load(LAB/'plots-logs/cases.json')
 d=LAB/'plots-age';d.mkdir(exist_ok=True)
 for label in sys.argv[1:]:
  data=[]
  for k,v in cases.items():
   if label!=v['label']:continue
   p=d/(k+'.json')
   if not p.exists():p.write_text(json.dumps(plots(v))+'\n')
   data+=load(p)
  (LAB/('plots-check-'+label+'.json')).write_text(json.dumps(data,indent=1)+'\n')
  print(label,len(data),'checks',C.Counter((a['order_count'],a['verified'],a['current']) for a in data))
