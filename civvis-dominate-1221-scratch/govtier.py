# When is a Plaza tier building on the live menu: does it follow the government held now, or any ever held?
import json,subprocess,gzip,collections,sys
from concurrent.futures import ProcessPoolExecutor
R='/Users/civvis/CIVVIS'
T={'AUTOCRACY':1,'OLIGARCHY':1,'CLASSICAL_REPUBLIC':1,'MONARCHY':2,'MERCHANT_REPUBLIC':2,'THEOCRACY':2,'COMMUNISM':3,'DEMOCRACY':3,'FASCISM':3,'CORPORATE_LIBERTARIANISM':4,'DIGITAL_DEMOCRACY':4,'SYNTHETIC_TECHNOCRACY':4}
B={'CONQUEST':1,'TALL':1,'WIDE':1,'CITYSTATES':2,'FAITH':2,'SPIES':2,'CULTURE':3,'MILITARY':3,'SCIENCE':3}
tier=lambda g:T.get(str(g).replace('GOVERNMENT_',''),0)
def strs(o):
    if isinstance(o,str): yield o
    elif isinstance(o,dict):
        for k,v in o.items():
            yield k; yield from strs(v)
    elif isinstance(o,list):
        for v in o: yield from strs(v)
def rd(tag):
    b=subprocess.run(['git','-C',R,'show',f'origin/ledger:{tag}/events.jsonl.gz'],capture_output=True).stdout
    if not b: return []
    out=[]; seen=set()
    for l in gzip.decompress(b).splitlines():
        if b'"kind": "state"' not in l or b'DISTRICT_GOVERNMENT' not in l and b'BUILDING_GOV_' not in l: continue
        e=json.loads(l); t=e.get('turn')
        if t in seen or 'cities' not in e: continue
        seen.add(t); now=tier(e.get('government')); mx=max([tier(x) for x in e.get('used_governments') or []]+[now])
        for c in e['cities']:
            has=[x for x in strs(c.get('buildings') or []) if x.startswith('BUILDING_GOV_')]
            keys={k:v for k,v in c.items() if k!='buildings' and 'BUILDING_GOV_' in json.dumps(v)}
            if has or keys: out.append((tag[-16:],t,now,mx,sorted(x[13:] for x in has),{k:sorted({x[13:] for x in strs(v) if x.startswith('BUILDING_GOV_')}) for k,v in keys.items()}))
    return out
if __name__=='__main__':
    ls=subprocess.run(['git','-C',R,'ls-tree','--name-only','origin/ledger','runs/'],capture_output=True,text=True).stdout.split()
    tags=[x for x in ls if any(f'-202612{d:02d}T' in x for d in range(12,23))][-int(sys.argv[1]):]
    with ProcessPoolExecutor(6) as ex: A=list(ex.map(rd,tags,chunksize=2))
    print(len(tags),'games,',sum(bool(a) for a in A),'with a Plaza building offered or standing')
    print('fields',collections.Counter(k for a in A for r in a for k in r[5]))
    M=collections.defaultdict(collections.Counter)
    for a in A:
        for _,t,now,mx,has,keys in a:
            offered=set(x for k,v in keys.items() for x in v)
            for need in(1,2,3):
                of=any(B.get(x)==need for x in offered)
                if need>1 and not any(B.get(x)==need-1 for x in has): continue      # the tier below must stand
                if any(B.get(x)==need for x in has): continue
                M[need,'now ok' if now>=need else 'now below','ever ok' if mx>=need else 'never reached']['offered' if of else 'not offered']+=1
    for k,v in sorted(M.items()): print('tier',k,dict(v))
    lo=[(r[0],r[1],r[2],r[3],r[5]) for a in A for r in a if any(B.get(x,0)>r[2] for v in r[5].values() for x in v)]
    print('offered while the current government is below its tier:',len(lo),lo[:4])
