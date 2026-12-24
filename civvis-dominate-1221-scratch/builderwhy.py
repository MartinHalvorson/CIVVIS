import json,subprocess,sys,os,re,glob,collections
from concurrent.futures import ThreadPoolExecutor
S='/Users/civvis/civvis-dominate-1221-scratch/'; b=sys.argv[1]; N=int(sys.argv[2]); os.makedirs(S+'why',exist_ok=True)
force=[t for l in open('/Users/civvis/CIVVIS/deploy/live-force-on.txt') for t in l.split('#')[0].replace(',',' ').split()]
def one(r):
    v=str(json.load(open(S+f'logs/{r}/summary.json')).get('victory_target') or 'science').lower()
    seen=set(); bt=0; lo=1
    for l in open(S+f'logs/{r}/events.jsonl',errors='replace'):
        if '"favor_sources"' in l:
            e=json.loads(l)
            if e['turn'] not in seen: seen.add(e['turn']); bt+=sum(u['kind']=='UNIT_BUILDER' for u in e['units'])
    ts=sorted(seen); cmd=['nice','-n','15',S+b,'--mirror',S+'logs/'+r,'--serve','--fresh-board','--resumed','--explain','--players','6','--victory',v]
    for g in force: cmd+=['--with',g]
    p=subprocess.run(cmd,input=''.join(f'{t}\n' for t in ts),capture_output=True,text=True,timeout=560)
    open(S+f'why/{b}-{r}.err','w').write(p.stderr); open(S+f'why/{b}-{r}.out','w').write(p.stdout)
    C=collections.Counter()
    for l in p.stderr.splitlines():
        if re.search(r'builder',l,re.I) and '[why]' in l:
            m=re.sub(r'^\[why\] t\d+ ','',l); h,_,why=m.partition(' | ')
            h=re.sub(r'\(?-?\d+(, -?\d+\))?','#',h); why=re.sub(r'\(?-?\d+(, -?\d+\))?','#',why.split('[civ6')[0])
            C[(h[:80],why[:90])]+=1
    return r,len(ts),bt,C
R=sorted(os.path.basename(os.path.dirname(f)) for f in glob.glob(S+'logs/*/events.jsonl')); R=R[::max(1,len(R)//N)][:N]
with ThreadPoolExecutor(3) as ex: Q=list(ex.map(one,R))
T=collections.Counter(); 
for r,n,bt,C in Q: T+=C
print(len(Q),'games',sum(q[1] for q in Q),'turns',sum(q[2] for q in Q),'builder-turns')
H=collections.Counter()
for (h,w),n in T.items(): H[h]+=n
for h,n in H.most_common(16):
    print(n,h); [print('      ',m,w) for (hh,w),m in T.most_common() if hh==h][:0]
    for (hh,w),m in [x for x in T.most_common() if x[0][0]==h][:3]: print('      ',m,w)
