# goals4.py BINARY OUT EVERY: the same recorded boards of the computer seats under each goal: what does the seat order?
import json,os,subprocess,sys,shutil,glob,collections
B,OUT,EVERY=os.path.abspath(sys.argv[1]),sys.argv[2],int(sys.argv[3])
SC='/private/tmp/claude-501/s/719078241382/scratchpad/'; H=os.path.expanduser('~/civvis-civ6-runs/hotseat/')
force=[t for l in open('/Users/civvis/CIVVIS/deploy/live-force-on.txt') for t in l.split('#')[0].replace(',',' ').split()]
GOALS=['diplomatic','science','culture','religious']; R=[]
files=[f for p in('103652','124449','140811','165033') for f in sorted(glob.glob(H+'single-20261224T%sZ/*-p[135]/events.jsonl'%p))]
for n,f in enumerate(files):
    d=os.path.dirname(f); lines=open(f,errors='ignore').read().splitlines(True); at={}
    for i,l in enumerate(lines):
        if '"kind":"state"' in l:
            e=json.loads(l)
            if not e.get('frame') and e['turn'] not in at: at[e['turn']]=i
    for t in range(20+(n*7)%EVERY,max(at)+1,EVERY):
        if t not in at: continue
        q=SC+OUT+'/%s-%s'%(d.split('/')[-1][-20:],t); shutil.rmtree(q,ignore_errors=True); os.makedirs(q)
        for m in os.listdir(d):
            if m!='events.jsonl': os.symlink(d+'/'+m,q+'/'+m)
        open(q+'/events.jsonl','w').writelines(lines[:at[t]+1]); st=json.loads(lines[at[t]])
        for g in GOALS:
            cmd=['nice','-n','15',B,'--mirror',q,'--turn',str(t),'--players','6','--victory',g]
            for x in force: cmd+=['--with',x]
            try: J=json.loads([l for l in subprocess.run(cmd,capture_output=True,text=True,timeout=300).stdout.splitlines() if l.startswith('{')][-1])
            except Exception as x: R.append(dict(seat=d.split('/')[-1][-20:],t=t,g=g,fail=str(x)[:100])); continue
            R.append(dict(seat=d.split('/')[-1][-20:],t=t,g=g,cities=[dict(id=c.get('id'),name=c.get('name'),d=c.get('districts'),b=c.get('buildings'),p=c.get('producing') or c.get('production')) for c in (st.get('cities') or [])],rel=bool(st.get('founded_religions')) or st.get('religion'),orders=J['orders']))
        shutil.rmtree(q,ignore_errors=True)
json.dump(R,open(SC+OUT+'.json','w')); print(len(R),'replays,',sum('fail' in r for r in R),'failed')
C=collections.defaultdict(collections.Counter)
for r in R:
    for o in r.get('orders',[]):
        k=o.get('kind'); v=str(o.get('verb'))
        if k in('produce','produce_next','purchase','buy','research','civic','policy','slot_policy'): C[k+' '+v][r['g']]+=1
        else: C['- '+str(k)][r['g']]+=1
rows=sorted(C.items(),key=lambda x:-max(x[1].values()))
print('%-52s'%''+''.join('%11s'%g for g in GOALS))
for k,c in rows[:95]: print('%-52s'%k[:52]+''.join('%11d'%c[g] for g in GOALS))
