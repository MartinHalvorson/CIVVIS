import os,subprocess as sp,json,gzip,io,sys
from pathlib import Path
d=Path(os.environ['D']); paths=json.loads((d/'event_paths.json').read_bytes())
def parse(tag,min_turn):
 out=d/'flight-detail';out.mkdir(exist_ok=True)
 for p,(item,h) in sorted(paths.items()):
  if item!=tag:continue
  key=p.split('/')[1]
  dest=out/key
  if dest.exists():continue
  data=sp.check_output(['git','cat-file','blob',h],env=dict(os.environ,GIT_NO_LAZY_FETCH='1'))
  seen=set()
  with dest.open('w')as f:
   for raw in gzip.GzipFile(fileobj=io.BytesIO(data)):
    if b'"state"'not in raw:continue
    q=json.loads(raw)
    if q.get('kind')!='state' or q['turn']<min_turn:continue
    t=q['turn']
    if t in seen:continue
    seen.add(t)
    centers=[c for c in q['cities'] if any(a.get('type')=='DISTRICT_SPACEPORT'for a in c.get('districts',[]))]
    subj={k:v for k,v in q.items()if any(t in k for t in ['resource','power','science','research','great_person'])}
    if len(seen)==1:print(key,'fields',list(subj),list(centers[0])if centers else '-',flush=True)
    print(json.dumps(dict(t=t,seat=subj,cities=centers,techs=q['techs'])),file=f)
if __name__=='__main__':
 for tag in sys.argv[1:]:parse(tag,135)
