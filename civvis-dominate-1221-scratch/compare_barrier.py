# compare_barrier.py OLD NEW PER_SEAT: turns with a barrier ordered (all) or only offered (PER_SEAT each); who orders one, and what else changes?
import json,os,subprocess,shutil,sys,collections,glob
OLD,NEW,N=os.path.abspath(sys.argv[1]),os.path.abspath(sys.argv[2]),int(sys.argv[3]); SC='/private/tmp/claude-501/s/719078241382/scratchpad/'; H=os.path.expanduser('~/civvis-civ6-runs/hotseat/'); FB='BUILDING_FLOOD_BARRIER'
force=[t for l in open('/Users/civvis/CIVVIS/deploy/live-force-on.txt') for t in l.split('#')[0].replace(',',' ').split()]
B=collections.Counter(); rep=collections.Counter(); diff=collections.Counter(); bad=0; turns=0; left=[]
for r in('103652','124449','140811','165033'):
    for d in sorted(glob.glob(H+'single-20261224T%sZ/*-p[135]/'%r)):
        ordered=set(); offered=set()
        for l in open(d+'decisions.jsonl',errors='ignore'):
            if FB not in l: continue
            e=json.loads(l); D=e.get('decision') or {}
            if (D.get('frame') or 0)==0 and any(o.get('kind')=='produce' and o.get('verb')==FB for o in e.get('orders') or []): ordered.add(D['turn'])
        for l in open(d+'events.jsonl',errors='ignore'):
            if '"kind":"state"' in l and FB in l:
                e=json.loads(l)
                if not e.get('frame') and any(b['t']==FB for c in e['cities'] for b in c.get('buildable') or []): offered.add(e['turn'])
        o=sorted(offered-ordered); o=[o[i*len(o)//N] for i in range(N)] if len(o)>N else o
        for t in sorted(ordered)+o:
            q=SC+'wbar'; shutil.rmtree(q,ignore_errors=True); os.makedirs(q); st=None
            for n in os.listdir(d):
                if n!='events.jsonl': os.symlink(d+n,q+'/'+n)
            with open(q+'/events.jsonl','w') as w:
                for l in open(d+'events.jsonl',errors='ignore'):
                    w.write(l)
                    if '"kind":"state"' in l:
                        e=json.loads(l)
                        if e['turn']==t and not e.get('frame'): st=e; break
            if not st: continue
            turns+=1; K='ordered live' if t in ordered else 'only offered'
            for g in('diplomatic','civvis'):
                O={}
                for nm,b in(('old',OLD),('new',NEW)):
                    cmd=['nice','-n','15',b,'--mirror',q,'--turn',str(t),'--players','6','--victory',g]
                    for x in force: cmd+=['--with',x]
                    p=subprocess.run(cmd,capture_output=True,text=True,timeout=300)
                    try: O[nm]={x['subject']:x['verb'] for x in json.loads([l for l in p.stdout.splitlines() if l.startswith('{')][-1])['orders'] if x.get('kind')=='produce'}
                    except Exception: bad+=1; print('failed',nm,d[-12:],t,p.stderr[-200:]); O[nm]={}
                    B[(K,g,nm)]+=sum(v==FB for v in O[nm].values())
                for c in set(O['old'])|set(O['new']):
                    a,z=O['old'].get(c),O['new'].get(c)
                    if a==z: diff['same']+=1
                    elif a==FB: rep[z]+=1
                    else: diff['other change']+=1; diff[(a,z)]+=1
                left+=[(g,d[-12:-1],t,next((c['name'] for c in st['cities'] if c['id']==k),k)) for k,v in O['new'].items() if v==FB]
shutil.rmtree(SC+'wbar',ignore_errors=True)
print(turns,'turns,',bad,'failed'); [print(k,v) for k,v in sorted(B.items())]; print('built instead',rep.most_common(12)); print(diff.most_common(14)); print('still ordered',left[:20])
