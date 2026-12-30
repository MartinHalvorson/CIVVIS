from read import *
from rhai_war_fit import hexdist
import gzip
def dest(o):return [o['dest_x'],o['dest_y']]
def xy(c):return [c['x'],c['y']]
def extract(d,h,w):
 def unit(u):
  return [u.get('kind',u.get('type',''))[5:],u['x'],u['y'],u.get('combat'),u.get('class','')]
 threats=[unit(u)for r in d['rivals'] if r.get('at_war') for u in r.get('units',[]) if u.get('combat')and 'x'in u]
 barbs=[unit(u)for u in d.get('hostiles',[]) if u.get('combat') and u.get('player')==63]
 cities=[(c['name'],xy(c),c['damage'],c.get('defense'),c.get('walls'),c.get('under_siege'))for c in d['cities']]
 return dict(threats=threats,barbs=barbs,cities=cities,width=w,own=next((xy(u) for u in d['units'] if u['id']==h['uid']),None))
def run():
 allq={}
 for i,q in enumerate(json.load(open('cases.json'))):
  toread=[x for x in hs if x['tag']==q['tag'] and x['gone']];snaps={}
  if not toread:continue
  for l in gzip.open(q['file']):
   if b'"kind": "state"'in l or b'"kind":"state"'in l:
    v=json.loads(l);t=v['turn']
    if t>max(x['t']for x in toread)+7:break
    for x in toread:
     if not x['t']<=t<=x['t']+6:continue
     if v.get('frame',0)!=(x['f']if x['t']==t else 0):continue
     snaps.setdefault((x['t'],x['uid']),{})[t]=extract(v,x,width)
   elif b'"width"'in l:width=json.loads(l)['width']
  for key,s in snaps.items():allq[q['tag']+'-'+str(key[0])+'-'+str(key[1])]=s
 json.dump(allq,open('lost.json','w'))
def get(x):
 return lost[x['tag']+'-'+str(x['t'])+'-'+str(x['uid'])]
if not Path('lost.json').exists():run()
lost=json.load(open('lost.json'))
def dist(s,pos,keys=('threats','barbs')):
 return min([hexdist(pos,u[1:3],s['width']) for k in keys for u in s[k] if u[4] not in ['PROMOTION_CLASS_RECON']and 'NAVAL' not in u[4]]+[99])
def rank(x):
 states=get(x);s=states[str(x['t'])]
 def details(o):
  p=dest(o)
  c=next((c for c in s['cities']if c[1]==p),None)
  taken=c and not any(d[1]==p for d in list(states.values())[-1]['cities'])
  return f"{c[0][:8]}{c[2]}{'!'if taken else ''} d{dist(s,p)} +{y(o,'food')}/{y(o,'production')}"if c else 'abroad'
 print(x['tag'][-7:],x['t'],x['lane'][:3],x['name'][:10],dist(s,x['origin']),details(x['m']),[details(o) for o in nearby(x)][:5])
if __name__=='__main__':
 for x in hs:
  if x['gone'] and home(x):rank(x)

