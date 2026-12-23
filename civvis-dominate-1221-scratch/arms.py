import json,sys,math,glob,os
d=sys.argv[1]; base=sys.argv[2]
def load(a): return {r['seed']:r for r in map(json.loads,open(f'{d}/{a}.jsonl'))}
B=load(base)
def mean(x): return sum(x)/len(x) if x else float('nan')
def pt(r,t,k):
    m=r['marks'].get(str(t)); s=r.get('seat',0)
    try: return m[s][k]
    except Exception: return None
names=[base]+sorted(os.path.basename(f)[:-6] for f in glob.glob(d+'/*.jsonl') if os.path.basename(f)[:-6]!=base)
cap=251
for a in names:
    R=load(a); seeds=sorted(set(R)&set(B))
    fin=[(R[s]['finish'] or cap) for s in seeds]; dif=[(R[s]['finish'] or cap)-(B[s]['finish'] or cap) for s in seeds]
    se=(sum((x-mean(dif))**2 for x in dif)/max(1,len(dif)-1))**.5/max(1,len(dif))**.5
    won=sum(1 for s in seeds if (R[s].get('first_victory') or {}).get('ours'))
    keys=[k for k in ('techs','boosted_techs','techs_boosted','science','production','cities') if pt(R[seeds[0]],100,k) is not None]
    print(f"{a:12} n={len(seeds)} won={won} finish={mean(fin):.1f} landed={sum(1 for s in seeds if R[s]['finish'])} diff={mean(dif):+.1f}±{se:.1f}", {k:round(mean([pt(R[s],100,k) or 0 for s in seeds]),1) for k in keys}, 't150',{k:round(mean([pt(R[s],150,k) or 0 for s in seeds]),1) for k in keys})
