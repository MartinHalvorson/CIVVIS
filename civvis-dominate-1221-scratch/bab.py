import json,os,glob,concurrent.futures as cf,collections
R=os.path.expanduser('~/civvis-civ6-runs/control/'); T=json.load(open(os.path.expanduser('~/civvis-main/data/techs.json')))
pre={k:v.get('requires') or v.get('prereqs') or [] for k,v in T.items()}
def one(p):
    out=[]; seen={}
    for l in open(p,errors='replace'):
        if 'BABYLON' not in l or not('"kind": "state"' in l or '"kind":"state"' in l): continue
        s=json.loads(l)
        for r in s.get('rivals') or []:
            if not r.get('tech_names'): continue
            who='B' if 'BABYLON' in r['civ'] else 'O'
            t={x[5:].lower() for x in r['tech_names']}
            old=seen.get(r['player'])
            if old is not None:
                new=t-old
                for n in new:
                    if n in pre: out.append((who,s['turn'],n,[q for q in pre[n] if q not in t],len(new)))
            seen[r['player']]=t
    return p,out
if __name__=='__main__':
    ps=[p for p in glob.glob(R+'*/events.jsonl') if os.path.getsize(p)>3e6]
    c=collections.Counter(); ex=[]
    with cf.ProcessPoolExecutor(4) as x:
        for p,o in x.map(one,ps):
            for w,t,n,m,k in o:
                c[w,'gained']+=1
                if m: c[w,'without a prerequisite']+=1; ex.append((w,os.path.basename(os.path.dirname(p))[-17:],t,n,m,k))
                if k>1: c[w,'in a turn with several']+=1
    print(len(ps),dict(c)); [print(e) for e in ex[:24]]
