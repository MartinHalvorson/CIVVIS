# When does each live six-player seat (Diplomatic victory on) hold the Diplomatic Quarter, and what do embassies pay?
import json,subprocess,gzip,collections,re,statistics as S,pickle
from concurrent.futures import ProcessPoolExecutor
R='/Users/civvis/CIVVIS'
def show(p): return subprocess.run(['git','-C',R,'show',f'origin/ledger:{p}'],capture_output=True).stdout
def rd(tag):
    try: s=json.loads(show(f'{tag}/summary.json') or b'{}')
    except Exception: return None
    b=show(f'{tag}/events.jsonl.gz')
    if not b: return None
    first={}; emb={}; fpt={}; offer=None; last=0; techs={}; riv=0; diff=None; dvp=None; q=None
    for l in gzip.decompress(b).splitlines():
        if b'"kind": "state"' not in l:
            if diff is None and b'"kind": "seat"' in l: diff=json.loads(l).get('difficulty')
            continue
        e=json.loads(l); t=e.get('turn')
        if 'cities' not in e or t==last: continue
        last=t; riv=max(riv,len(e.get('rivals') or [])); m=re.search(r'\+(\d+) from Embass',e.get('favor_sources') or ''); emb[t]=int(m[1]) if m else 0; fpt[t]=e.get('favor_per_turn') or 0; dvp=e.get('dvp')
        for c in e['cities']:
            j=json.dumps({k:c.get(k) for k in('districts','buildings')})
            for k in('DIPLOMATIC_QUARTER','CONSULATE','CHANCERY','DISTRICT_GOVERNMENT','DISTRICT_CAMPUS','DISTRICT_HARBOR'):
                if k in j and k not in first: first[k]=t
            if offer is None and 'DIPLOMATIC_QUARTER' in json.dumps(c.get('buildable') or ''): offer=t
            if q is None and 'DIPLOMATIC_QUARTER' in json.dumps(c.get('producing') or ''): q=t
    return dict(tag=tag[12:],diff=diff,lane=str(s.get('assigned_target') or s.get('victory_target') or s.get('target') or ''),won=bool((s.get('outcome') or {}).get('won')),last=last,first=first,offer=offer,begun=q,emb=emb,fpt=fpt,riv=riv,keys=sorted(s)[:0])
if __name__=='__main__':
    ls=subprocess.run(['git','-C',R,'ls-tree','--name-only','origin/ledger','runs/'],capture_output=True,text=True).stdout.split()
    tags=[x for x in ls if any(f'civvis-t11-202612{d:02d}T' in x for d in range(1,23))]
    with ProcessPoolExecutor(8) as ex: X=[x for x in ex.map(rd,tags,chunksize=2) if x]
    pickle.dump(X,open('/private/tmp/claude-501/s/925671207554/scratchpad/dq.pkl','wb')); print(len(tags),len(X),collections.Counter((x['lane'],x['diff']) for x in X).most_common(14))
