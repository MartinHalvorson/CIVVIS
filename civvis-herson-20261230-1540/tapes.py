import json,gzip,collections as co,sys,time,os
from pathlib import Path
from rhai_war_fit import hexdist
def xy(d):return [d['x'],d['y']]
def digest(r):
 states={};verified={};width=0;stop=105;why=co.Counter()
 for l in gzip.open(r['file']):
  if b'"kind": "state"'in l or b'"kind":"state"'in l:
   x=json.loads(l);t=x['turn']
   if t>stop:break
   if t in states or x.get('terminal_snapshot'):continue
   u=x['units'];c=x['cities']
   states[t]={'cities':[xy(v)for v in c],'pop':sum(y['pop']for y in c),'mil':sum(y.get('class') not in [None,'PROMOTION_CLASS_RECON']and y.get('combat',0)>0 for y in u),'war':any(y.get('at_war')for y in x['rivals']),'w':{y['id']:xy(y)+[y['hp']] for y in u if y['kind']=='UNIT_WARRIOR'},'s':{y['id']:xy(y)+[y.get('moves')]for y in u if y['kind']=='UNIT_SETTLER'}}
  elif not width and b'"width"'in l:
   width=json.loads(l).get("width")
  elif b'FOUND_CITY'in l:
   x=json.loads(l)
   if x['kind']=='order_verified'and x['verb']=='FOUND_CITY':verified[x['subject']]=x['turn']
 assert width>0
 return dict(label=r['label'],tag=r['tag'],lane=r['lane'],width=width,states=states,verified=verified)
if __name__=='__main__':
 a=list(json.load(open('cases.json')).values())
 a.append(dict(label='nubia',lane='religious',tag='civvis-t12-20261230T150352Z',file='nubia.gz'))
 start=time.time()
 for label in sys.argv[1:]:
  d=Path("series");d.mkdir(exist_ok=True)
  for r in a:
   if r["label"]!=label:continue
   path=d/(r["tag"]+".json")
   if path.exists():continue
   out=digest(r)
   print(r['tag'],len(out['states']),len(out['verified']),round(time.time()-start,2),flush=True)
   path.write_text(json.dumps(out))
