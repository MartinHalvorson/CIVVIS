from pathlib import Path
import gzip,os,json,shutil,collections
from live_status import tree_blobs
l=Path(os.environ['LAB']);ref=(l/'start-revisions.txt').read_text().splitlines()[1]
cases=json.load((l/'slot-candidates.json').open());tags=sorted(set(x['tag'] for x in cases))
from trades_exact import origin,dest,coords
from candidates import spec
root=l/'slot-boards';root.mkdir(exist_ok=True)
def src(t):return root/t/'events.jsonl'
def needs():
 for t in tags:
  if src(t).exists():continue
  src(t).parent.mkdir(exist_ok=True)
  stored=l/'replay'/t/'events.jsonl'
  if stored.exists():os.link(stored,src(t))
  else:yield f'runs/{t}/events.jsonl.gz'
for path,b in tree_blobs(Path.cwd(),ref,list(needs())):src(path.split('/')[1]).write_bytes(gzip.decompress(b))
out=[]
for t in tags:
 hypotheses=[r for r in cases if r['tag']==t]; starts=[]
 prev=None
 for line in src(t).open('rb'):
  if b'"kind":"state"' not in line and b'"kind": "state"' not in line:continue
  b=json.loads(line)
  if b.get('kind')!='state':continue
  if prev:
   prior={(x['trader'],origin(x),dest(x)) for x in prev['trade_routes']}
   for item in b['trade_routes']:
    if (item['trader'],origin(item),dest(item)) in prior:continue
    u=next((z for z in prev['units'] if z['id']==item['trader'] and z['kind']=='UNIT_TRADER'),None)
    if not u or u['moves']<=0 or coords(u)!=origin(item):continue
    quotes=[q for q in prev.get('route_options',[]) if origin(q)==origin(item)]
    if not any(dest(q)==dest(item) for q in quotes):continue
    r=next((r for r in hypotheses if r['trader']==item['trader'] and abs(r['t']-prev['turn'])<=1 and tuple(r['origin'])==origin(item)),None)
    if not r:continue
    c=next(c for c in prev['cities'] if coords(c)==origin(item));pop=c['pop']
    used=[d['type'] for d in c['districts'] if spec(d['type'][9:].lower())]
    built=[d['type'] for d in c['districts'] if d['type'] in used and d['complete']]
    cap=c['district_capacity']
    if not ((len(built)>=cap)!=(len(used)==cap)):continue
    out.append(dict(**{**r,'t':prev['turn'],'frame':prev['frame']},at=origin(item),to=dest(item),unit=item['trader'],quotes=len(quotes),districts=used,built_types=built,max_food=max(q['yields']['food'] for q in quotes),remaining=c['growth_threshold']-c['food'],surplus=c['food_surplus'],native=True))
  prev=b
print('starts from immediate predecessor with trading unit and quote',len(out),collections.Counter(x['kind'] for x in out))
print('with food quote',sum(x['max_food']>0 for x in out),'unique decisions',len(set((r['tag'],r['t'],r['frame']) for r in out)))
(l/'slot-quotes.json').write_text(json.dumps(out,indent=1)+'\n')
