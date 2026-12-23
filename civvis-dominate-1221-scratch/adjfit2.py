# host-paid minus model per district, beside neighbour counts: adjfit.py LEADER...
import sys,json,os,re
sys.path.insert(0,'tools'); import civ6_yield_drift as y
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
B=os.path.expanduser('~/civvis-the-board-reads-the-hosts-power-e2df/target/ci/civvis_orders'); R=os.path.expanduser('~/civvis-civ6-runs/control/')
rank={r[0]:r for r in json.load(open(S+'rank-gp.json'))}
Y={'campus':'science','seowon':'science','observatory':'science','theater_square':'culture','acropolis':'culture','commercial_hub':'gold','suguba':'gold','harbor':'gold','royal_navy_dockyard':'gold','cothon':'gold','industrial_zone':'production','hansa':'production','holy_site':'faith','lavra':'faith'}
H={'theater_square':'Theater Square','campus':'Campus','commercial_hub':'Commercial Hub','harbor':'Harbor','industrial_zone':'Industrial Zone','holy_site':'Holy Site','hansa':'Hansa'}
def nb(x,yy):
    o=[(1,0),(-1,0)]+([(0,1),(-1,1),(0,-1),(-1,-1)] if yy%2==0 else [(1,1),(0,1),(1,-1),(0,-1)])
    return [(x+a,yy+b) for a,b in o]
import glob
def runs(who):
    for f in sorted(glob.glob(R+'*/events.jsonl')):
        with open(f,errors='ignore') as h:
            for i,l in enumerate(h):
                m=re.search(r'LEADER_[A-Z_]+',l)
                if m: break
                if i>400: break
        if m and who in m.group(0): yield [who,os.path.basename(os.path.dirname(f))]
for who,r in [(w,r) for w in sys.argv[1:] for r in runs(w)]:
    print('##',who,r[1]); st=y.load_states(R+r[1]); seen=set()
    T=sorted(st); turns=sorted({T[-1],T[len(T)*3//4],T[len(T)//2]}) if T else []
    for t in turns:
        s=st[t]
        try: d=y.dump_mirror(B,R+r[1],t)
        except Exception as e: print(who,t,'dump failed',str(e)[:80]); continue
        plots={}
        for l in open(R+r[1]+'/events.jsonl',errors='ignore'):
            if '"tiles"' not in l[:500000] : continue
            try: e=json.loads(l)
            except Exception: continue
            if e.get('kind')!='tiles' or not isinstance(e.get('plots'),list): continue
            if e.get('turn',0)>t: break
            for p in e['plots']: plots[(p['x'],p['y'])]=p
        D={}; W=set()
        for c in s['cities']:
            for q in c.get('districts',[]):
                if q.get('complete'):
                    k=q['type'].replace('DISTRICT_','')
                    (W.add((q['x'],q['y'])) if k=='WONDER' else D.__setitem__((q['x'],q['y']),k))
        for x in y.city_comparisons(s,d):
            src=x['host'].get('yield_sources') or {}
            for q in (x['model'].get('ledger') or {}).get('districts',[]):
                k=q['district']
                if k not in H: continue
                yl=Y[k]; m=re.search(r'\+([\d.]+) from '+H[k],src.get(yl) or ''); paid=float(m.group(1)) if m else 0.0
                if not m and 'Districts' not in (src.get(yl) or '') and not src: continue
                N=nb(q['x'],q['y']); nd=sum(n in D for n in N); nw=sum(n in W for n in N); J=sum('JUNGLE' in str(plots.get(n,{}).get('f')) for n in N if n not in D and n not in W); C=sum('COAST' in str(plots.get(n,{}).get('t')) for n in N); F=sum('FARM' in str(plots.get(n,{}).get('im')) for n in N)
                me=plots.get((q['x'],q['y']),{}); river=bool(me.get('rv')) or bool(me.get('ri'))
                key=(q['x'],q['y'],paid)
                if key in seen: continue
                seen.add(key)
                print(f"{who[:9]:9} t{t:3} {x['name'][:11]:11} {k:15} paid {paid:4.1f} model {q['yields'][yl]:4.1f} gap {paid-q['yields'][yl]:+4.1f} | districts {nd} wonders {nw} river {int(river)} jungle {J} coast {C} farm {F}")
