# replay logged turns where a ruined city was offered its repair: does the decider order it?
import json,glob,subprocess,sys,collections
from concurrent.futures import ThreadPoolExecutor
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; BIN=S+sys.argv[1]; per=int(sys.argv[2]) if len(sys.argv)>2 else 3
force=[t for l in open('/Users/civvis/CIVVIS/deploy/live-force-on.txt') for t in l.split('#')[0].replace(',',' ').split()]
jobs=[]
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    seen=-1; turns=[]
    for l in open(f,errors='replace'):
        if '"favor_sources"' not in l: continue
        e=json.loads(l)
        if e['turn']==seen: continue
        seen=e['turn']; ids={}
        for c in e['cities']:
            if any(d['type']=='DISTRICT_CITY_CENTER' and d['pillaged'] for d in c['districts']):
                m={b['t']:b for b in c.get('buildable') or []}
                if 'DISTRICT_CITY_CENTER' in m: ids[c['id']]=(c['name'],c.get('producing'))
        if ids: turns.append((seen,ids))
    if turns:
        for i in sorted({0,len(turns)//2,len(turns)-1})[:per]: jobs.append((f.rsplit('/',1)[0],)+turns[i])
def one(j):
    d,t,ids=j; v=json.load(open(d+'/summary.json')).get('victory_target') or 'science'
    cmd=['nice','-n','10',BIN,'--mirror',d,'--turn',str(t),'--players','6','--victory',str(v).lower()]
    for g in force: cmd+=['--with',g]
    p=subprocess.run(cmd,capture_output=True,text=True,timeout=170)
    try: o=json.loads([l for l in p.stdout.splitlines() if l.startswith('{')][-1])['orders']
    except Exception: return d[-20:],t,'failed',p.stderr[-200:]
    pr={x.get('subject'):x.get('verb') for x in o if x.get('kind')=='produce'}
    return d.split('/')[-1][-16:],t,[(ids[i][0],ids[i][1],pr.get(i)) for i in ids]
with ThreadPoolExecutor(4) as ex: R=list(ex.map(one,jobs))
c=collections.Counter()
for r in R:
    print(*r)
    if r[2]!='failed':
        for _,_,v in r[2]: c['repairs' if v=='DISTRICT_CITY_CENTER' else 'other order' if v else 'no order']+=1
print(len(R),'turns',dict(c))
