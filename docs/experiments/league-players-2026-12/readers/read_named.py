"""read_named.py ROSTER BASE ARM...: clock_export tables with a line-up; each player's wins on the same maps, error clustered by game."""
import json,sys,collections,math,statistics as S
T={int(k):v for k,v in json.load(open(sys.argv[1]))['tables'].items()}
load=lambda p:{r['seed']:r for r in (json.loads(l) for l in open(p+'.jsonl') if l.startswith('{')) if 'winner' in r}
B=load(sys.argv[2])
def wins(r,s,who): return sum(1 for i in (r.get('winners') or [r['winner']]) if T[s][i]==who)
print('base',len(B),'games, end',round(S.mean(r['end_turn'] for r in B.values()),1),dict(collections.Counter(r['victory'] for r in B.values())))
for a in sys.argv[3:]:
    A=load(a); ks=sorted(B.keys()&A.keys())
    print(a,len(ks),'games, end',round(S.mean(A[k]['end_turn'] for k in ks),1),dict(collections.Counter(A[k]['victory'] for k in ks)))
    names=sorted({x for t in T.values() for x in t},key=lambda x:x!='jack')
    for who in names+['(all but jack)']:
        w=(lambda r,s:wins(r,s,who)) if who[0]!='(' else (lambda r,s:1-wins(r,s,'jack'))
        c={k:sum((x==who) if who[0]!='(' else x!='jack' for x in T[k]) for k in ks}; n=sum(c.values())
        if not n: continue
        d={k:w(A[k],k)-w(B[k],k) for k in ks}; m=sum(d.values())/n; G=len(ks)
        se=math.sqrt(sum((d[k]-m*c[k])**2 for k in ks)*G/(G-1))/n
        b=sum(w(B[k],k) for k in ks); x=sum(w(A[k],k) for k in ks)
        how=lambda R:dict(collections.Counter(R[k]['victory'] for k in ks if w(R[k],k)))
        print(f"  {who:15}{n:5} seats {100*b/n:5.1f}% -> {100*x/n:5.1f}%  {100*m:+5.1f} (error {100*se:.1f}, z {m/se if se else 0:+.1f}) {how(B)} -> {how(A)}")
