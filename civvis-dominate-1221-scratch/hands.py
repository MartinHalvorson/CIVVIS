# who else plays a computer seat: changes the host shows that our orders never asked for
import json,os,sys,collections
R=os.path.abspath(sys.argv[1]); b=os.path.basename(R)
def decisions(p):
    d=collections.defaultdict(list)
    f=f'{R}/{b}-{p}/decisions.jsonl' if p!='us' else f'{R}/decisions.jsonl'
    if not os.path.exists(f): return d
    for l in open(f,errors='replace'):
        try: e=json.loads(l)
        except ValueError: continue
        d[e.get('turn')].append(e)
    return d
for p in ('p1','p2','p3','p4','p5','us'):
    f=f'{R}/{b}-{p}/events.jsonl' if p!='us' else f'{R}/events.jsonl'
    if not os.path.exists(f): continue
    D=decisions(p)
    if p in('p1',) and '-v' in sys.argv:
        k=next(iter(D.values()))[0]; print('decision keys',{a:(str(v)[:120]) for a,v in k.items()})
    asked=collections.defaultdict(set)
    for t,es in D.items():
        for e in es:
            s=json.dumps(e)
            for g in ('GOVERNMENT_CHIEFDOM','GOVERNMENT_AUTOCRACY','GOVERNMENT_OLIGARCHY','GOVERNMENT_CLASSICAL_REPUBLIC','GOVERNMENT_MONARCHY','GOVERNMENT_THEOCRACY','GOVERNMENT_MERCHANT_REPUBLIC','GOVERNMENT_DEMOCRACY','GOVERNMENT_COMMUNISM','GOVERNMENT_FASCISM','GOVERNMENT_SYNTHETIC_TECHNOCRACY','GOVERNMENT_CORPORATE_LIBERTARIANISM','GOVERNMENT_DIGITAL_DEMOCRACY'):
                if g in s: asked[g].add(t)
    last='start'; line=[]; anarchy=set()
    for l in open(f,errors='replace'):
        if '"favor_sources"' not in l: continue
        e=json.loads(l); g=e.get('government'); t=e['turn']
        if g is None and t>15: anarchy.add(t)
        if g!=last:
            line.append(f"t{t}.{e.get('frame') or 0} {str(g).replace('GOVERNMENT_','')}"+('' if g is None or any(t-3<=a<=t for a in asked[g]) else ' (NOT OURS)')); last=g
    print(p,'anarchy turns',sorted(anarchy),'\n    ',' -> '.join(line))
