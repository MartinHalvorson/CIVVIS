# which step chose Bread and Circuses? replay a spread of the recorded turns, one at a time
import json,os,subprocess,sys,shutil,collections,re
B=os.path.abspath(sys.argv[1]); N=int(sys.argv[2]); H=os.path.expanduser('~/civvis-civ6-runs/hotseat/'); SC=os.getcwd()+'/'
force=[t for l in open('/Users/civvis/CIVVIS/deploy/live-force-on.txt') for t in l.split('#')[0].replace(',',' ').split()]
P=collections.Counter(); C=collections.Counter(); ex={}
for r in('103652','124449','140811','165033'):
    for s in('p1','p3','p5'):
        d=H+'single-20261224T%sZ/single-20261224T%sZ-%s/'%(r,r,s); turns=[]
        for l in open(d+'decisions.jsonl',errors='ignore'):
            try: e=json.loads(l)
            except Exception: continue
            D=e.get('decision') or {}; t=e.get('turn') or D.get('turn'); fr=D.get('frame') or e.get('frame') or 0
            if fr==0 and any(str(o.get('verb')).startswith('PROJECT_CONVERT_REACTOR_TO') for o in e.get('orders') or D.get('orders') or []) and t not in turns: turns.append(t)
        pick=turns[::max(1,len(turns)//N)][:N]
        for t in pick:
            q=SC+'wb'; shutil.rmtree(q,ignore_errors=True); os.makedirs(q)
            for n in os.listdir(d):
                if n!='events.jsonl': os.symlink(d+n,q+'/'+n)
            with open(q+'/events.jsonl','w') as w:
                for l in open(d+'events.jsonl',errors='ignore'):
                    w.write(l)
                    if '"kind":"state"' in l and json.loads(l)['turn']==t: break
            cmd=['nice','-n','15',B,'--mirror',q,'--turn',str(t),'--players','6','--victory',sys.argv[3],'--explain']
            for g in force: cmd+=['--with',g]
            p=subprocess.run(cmd,capture_output=True,text=True,timeout=300); out=p.stdout+p.stderr
            for l in out.splitlines():
                if l.startswith('[why]') and 'convert reactor' in l and ('starts' in l or 'switches' in l):
                    k='default' if ' production, about ' in l else 'scored' if 'worth ' in l else 'other'
                    C[(r[:4]+s,k)]+=1; ex.setdefault(k,l[:260]); P[l.split(' starts ')[-1].split(' switches to ')[-1].split(' project')[0].split(' | ')[0]]+=1
            shutil.rmtree(q,ignore_errors=True)
T=collections.Counter()
for (a,k),v in sorted(C.items()): print(a,k,v); T[k]+=v
print(T); print(P.most_common(12)); print(ex)
