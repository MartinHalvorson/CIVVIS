from pathlib import Path
import os,sys
d=Path(os.environ['D'])
sys.path.insert(0,str(d/'evidence'))
import market as m
import json,collections
def read(tag,source):
 dest=d/'deals'
 dest.mkdir(exist_ok=True)
 p=dest/tag
 if p.exists():return m.load(p)
 data=[]
 for segment,i,line in m.frames(source):
  if b'"deal_' not in line[:1400]or b'"state"'in line[:150]:continue
  e=json.loads(line)
  if e.get("kind") not in ("deal_offer","deal_response","deal_closed","deal_declined","deal_request","deal_expired"):continue
  data.append(dict(e,segment=segment,i=i))
 p.write_text(json.dumps(data))
 return data
if __name__=='__main__':
 cases=m.load(d/'market/games.json')
 for tag in sys.argv[1:] or sorted(cases):
  v=read(tag,cases[tag])
  print(tag,len(v),dict(collections.Counter(x['kind']for x in v)),flush=True)
  if len(sys.argv)>1:
   for x in v:
    if x.get('turn',0)>=155 and (x.get('direction')=='buy'or any(s in str(x)for s in ['ALUMINUM','COAL'])):print(str(x)[:348])
