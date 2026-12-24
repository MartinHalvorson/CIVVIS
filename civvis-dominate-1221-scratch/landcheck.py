# landcheck.py BINARY RUN STEP FEATURES: host pay minus ours on owned plots with one of FEATURES
import json,subprocess,collections,glob,sys
S='/Users/civvis/civvis-dominate-1221-scratch/'; b,run,step,fs=sys.argv[1],sys.argv[2],int(sys.argv[3]),sys.argv[4].split(',')
r=glob.glob(S+'logs/*'+run)[0].split('/')[-1]; C=collections.Counter()
for t in range(8,260,step):
    p=subprocess.run([S+b,'--mirror',S+'logs/'+r,'--turn',str(t),'--players','6','--victory','science','--dump-mirror'],capture_output=True,text=True)
    try: d=json.loads(p.stdout)
    except Exception: continue
    for q in d['plots']:
        if q.get('own') is True and q.get('f') in fs and not q.get('d') and not q.get('wo') and q.get('hy') and q.get('ty'):
            D={k:round(q['hy'].get(k,0)-q['ty'].get(k,0),2) for k in q['hy']}
            C[(q['im'] or 'unimproved','pillaged' if q.get('p') else '',json.dumps({k:v for k,v in D.items() if v}))]+=1
for k,n in C.most_common(): print(n,*k)
