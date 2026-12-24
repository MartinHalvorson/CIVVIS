# compare_projects.py OLD NEW PER_SEAT: replay turns with circuses or plant switches on record; which projects does each build order?
import json,os,subprocess,shutil,sys,collections,glob
OLD,NEW,N=os.path.abspath(sys.argv[1]),os.path.abspath(sys.argv[2]),int(sys.argv[3]); SC='/private/tmp/claude-501/s/719078241382/scratchpad/'; H=os.path.expanduser('~/civvis-civ6-runs/hotseat/')
force=[t for l in open('/Users/civvis/CIVVIS/deploy/live-force-on.txt') for t in l.split('#')[0].replace(',',' ').split()]
T=collections.defaultdict(collections.Counter); left=[]; bad=0; turns=0
for r in('103652','124449','140811','165033'):
    for d in sorted(glob.glob(H+'single-20261224T%sZ/*-p[135]/'%r)):
        want=set()
        for l in open(d+'decisions.jsonl',errors='ignore'):
            if 'PROJECT_BREAD' not in l and 'PROJECT_CONVERT' not in l: continue
            try: e=json.loads(l)
            except Exception: continue
            D=e.get('decision') or {}; fr=D.get('frame') or e.get('frame') or 0
            if D.get('turn') and fr<=1 and any(o.get('kind')=='produce' and str(o.get('verb')).startswith(('PROJECT_BREAD','PROJECT_CONVERT')) for o in e.get('orders') or []): want.add(D['turn'])
        want=sorted(want); want=[want[i*len(want)//N] for i in range(min(N,len(want)))] if len(want)>N else want
        for t in want:
            q=SC+'wcmp'; shutil.rmtree(q,ignore_errors=True); os.makedirs(q); st=None
            for n in os.listdir(d):
                if n!='events.jsonl': os.symlink(d+n,q+'/'+n)
            with open(q+'/events.jsonl','w') as w:
                for l in open(d+'events.jsonl',errors='ignore'):
                    w.write(l)
                    if '"kind":"state"' in l:
                        e=json.loads(l)
                        if e['turn']==t and not e.get('frame'): st=e; break
            if not st: continue
            turns+=1; C={c['id']:c for c in st['cities']}
            for g in('diplomatic','civvis'):
                for nm,b in(('old',OLD),('new',NEW)):
                    cmd=['nice','-n','15',b,'--mirror',q,'--turn',str(t),'--players','6','--victory',g]
                    for x in force: cmd+=['--with',x]
                    p=subprocess.run(cmd,capture_output=True,text=True,timeout=300)
                    try: o=json.loads([l for l in p.stdout.splitlines() if l.startswith('{')][-1])['orders']
                    except Exception: bad+=1; print('failed',nm,d[-12:],t,p.stderr[-200:]); continue
                    for x in o:
                        if x.get('kind')!='produce': continue
                        v=str(x['verb']); k=v[8:] if v.startswith('PROJECT_') else v.split('_')[0]
                        T[(g,nm)][k]+=1
                        if nm=='new' and v.startswith(('PROJECT_BREAD','PROJECT_CONVERT')):
                            c=C.get(x['subject']) or {}; left.append((g,d[-12:-1],t,c.get('name'),v[8:],'loyalty',c.get('loyalty'),c.get('loyalty_per_turn'),'power',c.get('power'),c.get('power_required') or c.get('power_needed')))
shutil.rmtree(SC+'wcmp',ignore_errors=True)
print(turns,'turns,',bad,'failed')
for k in sorted(T): print(k,sum(T[k].values()),T[k].most_common(16))
print(len(left),'left in the new build'); [print('  ',x) for x in left[:30]]
