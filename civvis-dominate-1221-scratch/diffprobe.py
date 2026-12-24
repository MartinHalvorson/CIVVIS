# diffprobe.py RUNSUFFIX CITY TURN: what one simulated turn changed for that city and seat 0
import json,glob,subprocess,sys,os
S='/Users/civvis/civvis-dominate-1221-scratch/'; g,n,t=sys.argv[1],sys.argv[2],int(sys.argv[3])
f=[x for x in glob.glob(S+'logs/*/events.jsonl') if g in x.split('/')[-2]][0]
o=subprocess.run([S+'live_divergence-diff',f,'--turns',f'{t}-{t}'],capture_output=True,text=True,env={**os.environ,'DIFFPROBE':n}).stdout
d=json.loads([l for l in o.splitlines() if '"probe"' in l][-1]); a,b=d['before'],d['after']
def walk(x,y,p,out):
    if isinstance(x,dict) and isinstance(y,dict):
        for k in sorted(set(x)|set(y),key=str): walk(x.get(k,'∅'),y.get(k,'∅'),p+'.'+str(k),out)
    elif isinstance(x,list) and isinstance(y,list) and len(x)==len(y) and len(x)<400:
        for i,(u,v) in enumerate(zip(x,y)): walk(u,v,p+f'[{i}]',out)
    elif x!=y: out.append((p,json.dumps(x,ensure_ascii=False)[:150],json.dumps(y,ensure_ascii=False)[:150]))
cs=lambda q:{str(c['id']):c for c in (q['cities'].values() if isinstance(q['cities'],dict) else [c[1] if isinstance(c,list) else c for c in q['cities']])}
A,B=cs(a),cs(b); cid=[i for i,c in A.items() if c['name']==n][0]
out=[]; walk(A[cid],B[cid],'city',out); walk(a['players'][0],b['players'][0],'seat',out)
for k in a:
    if k not in('cities','players','map','units'): walk(a[k],b.get(k),k,out)
skip=('visible','explored','seen','history','rng','last_seen')
for p,x,y in out:
    if not any(w in p for w in skip): print(p,'\n    ',x,'\n  →  ',y)
if len(sys.argv)>4:
    q=cs(a)[cid]; pos=q['pos']; print('\nCITY',n,cid,pos,{k:q[k] for k in q if k in('buildings','districts','wonders','queue','governor','pop')})
    for k in ('routes','trade_routes'):
        r=a.get(k); print(k,len(r) if r else r); [print('  ',json.dumps(x)[:300]) for x in (r.values() if isinstance(r,dict) else r or []) if str(cid) in json.dumps(x)]
    print({k:json.dumps(v)[:200] for k,v in a.items() if 'route' in k or 'incoming' in k})
