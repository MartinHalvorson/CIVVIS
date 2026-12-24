import json,glob,collections
from multiprocessing import Pool
def one(f):
    OP=collections.Counter(); U=collections.Counter(); N=collections.Counter(); ex=[]; rep=collections.Counter(); opx={}
    seen=set(); st={}
    for l in open(f,errors='replace'):
        if 'operation_refused' in l:
            e=json.loads(l)
            if e.get('kind')=='operation_refused':
                k=tuple(str(e.get(a))[:40] for a in ('operation','name','unit_kind','why','reasons')); s=(k,e.get('turn'),e.get('unit'))
                if s not in seen: seen.add(s); OP[k]+=1; opx.setdefault(k,l[:420])
        elif 'move_no_path' in l or 'no_path"' in l:
            try: e=json.loads(l)
            except Exception: continue
            w=e.get('why')
            if w in('move_no_path','host_refused_no_path','host_noop_no_path'):
                s=(e.get('turn'),e.get('unit') or e.get('subject'))
                if s in seen: continue
                seen.add(s); U[(e.get('unit_kind'),w)]+=1; rep[(e.get('unit') or e.get('subject'),e.get('x'),e.get('y'))]+=1
                if len(ex)<2: ex.append(l[:400])
    return f,OP,U,rep,ex,opx
if __name__=='__main__':
    OP=collections.Counter(); U=collections.Counter(); R=[]; X=[]; OX={}
    with Pool(6) as p:
        for f,a,b,r,x,ox in p.imap_unordered(one,sorted(glob.glob('/Users/civvis/civvis-dominate-1221-scratch/logs/*/events.jsonl'))):
            OP+=a; U+=b; R+=[n for n in r.values()]; X+=x
            for k in ox: OX.setdefault(k,ox[k])
    print('operation_refused'); [print(n,k) for k,n in OP.most_common(14)]; [print(OX[k]) for k,_ in OP.most_common(3)]
    print('no path by unit'); [print(n,k) for k,n in U.most_common(16)]
    print('same unit, same target repeated: once',sum(n==1 for n in R),'2-3',sum(2<=n<=3 for n in R),'4+',sum(n>=4 for n in R),'turns lost in 4+',sum(n for n in R if n>=4)); [print(x) for x in X[:4]]
