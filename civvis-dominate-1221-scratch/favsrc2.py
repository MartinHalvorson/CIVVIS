# The live host's own Favor breakdown, term by term, beside what the engine's rule would pay
import json,subprocess,gzip,collections,re,sys,pickle
from concurrent.futures import ProcessPoolExecutor
R='/Users/civvis/CIVVIS'
def rd(tag):
    b=subprocess.run(['git','-C',R,'show',f'origin/ledger:{tag}/events.jsonl.gz'],capture_output=True).stdout
    out=[]; seen=set()
    for l in gzip.decompress(b).splitlines() if b else ():
        if b'"kind": "state"' not in l or b'"favor_sources"' not in l: continue
        m=re.search(rb'"turn": (\d+)',l); t=int(m[1]) if m else 0
        if t%5 or t in seen: continue
        e=json.loads(l)
        if 'cities' not in e: continue
        seen.add(t); src={}
        for line in (e.get('favor_sources') or '').split('\n'):
            m=re.match(r'\s*([+-]?[\d.]+) (?:from )?(.*)',line)
            if m: src[m[2].strip()]=float(m[1])
        dq=any('DIPLOMATIC_QUARTER' in json.dumps(c.get('districts') or '') for c in e['cities'])
        out.append((tag[12:],t,e.get('government'),dq,src,e.get('favor_per_turn'),e.get('rivals')))
    return out
if __name__=='__main__':
    ls=subprocess.run(['git','-C',R,'ls-tree','--name-only','origin/ledger','runs/'],capture_output=True,text=True).stdout.split()
    tags=[x for x in ls if re.search(r'civvis-t1[12]-2026(12)\d\dT',x)][-260:]
    with ProcessPoolExecutor(8) as ex: X=[r for a in ex.map(rd,tags,chunksize=1) for r in a]
    pickle.dump(X,open('/private/tmp/claude-501/s/925671207554/scratchpad/favsrc2.pkl','wb'))
    print(len(tags),'games',len(X),'readings'); print('terms',collections.Counter(k for x in X for k in x[4]).most_common(20))
    print('Embassies term with / without the Quarter:',collections.Counter((x[3],any('mbass' in k for k in x[4])) for x in X))
    r=next(x for x in X if x[6]); print('rival fields',sorted(r[6][0]))
    print({k:v for k,v in r[6][0].items() if re.search('griev|embas|deleg|allia',k)})
