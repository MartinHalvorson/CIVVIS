# races.py OUT EVERY FROM NAME=BINARY...: boards of the shared-goals game under each seat's own goal, one row per build
import json,os,subprocess,sys,shutil,glob,collections
SC='/private/tmp/claude-501/s/719078241382/scratchpad/'; OUT,EVERY,FROM=sys.argv[1],int(sys.argv[2]),int(sys.argv[3])
BIN=[a.split('=') for a in sys.argv[4:]]; G=os.path.expanduser('~/civvis-civ6-runs/hotseat/single-20261224T214233Z')
GOAL={1:'culture',2:'diplomatic',3:'religious',4:'science',5:'culture'}
force=[t for l in open('/Users/civvis/CIVVIS/deploy/live-force-on.txt') for t in l.split('#')[0].replace(',',' ').split()]
LANE={g:[t for l in open('/Users/civvis/CIVVIS/deploy/lane-force-on/%s.txt'%g) for t in l.split('#')[0].replace(',',' ').split()] for g in set(GOAL.values()) if os.path.exists('/Users/civvis/CIVVIS/deploy/lane-force-on/%s.txt'%g)}
C=collections.defaultdict(collections.Counter); other=collections.Counter(); N=collections.Counter()
for p,goal in GOAL.items():
    d=glob.glob(G+'/*-p%d'%p)[0]; lines=open(d+'/events.jsonl',errors='ignore').read().splitlines(True); at={}
    if lines and not lines[-1].endswith('\n'): lines.pop()
    for i,l in enumerate(lines):
        if '"kind":"state"' in l:
            e=json.loads(l)
            if not e.get('frame') and e['turn'] not in at: at[e['turn']]=i
    for t in range(FROM+p%EVERY,max(at)+1,EVERY):
        if t not in at: continue
        q=SC+OUT+'/p%d-%d'%(p,t); shutil.rmtree(q,ignore_errors=True); os.makedirs(q)
        for m in os.listdir(d):
            if m!='events.jsonl': os.symlink(d+'/'+m,q+'/'+m)
        open(q+'/events.jsonl','w').writelines(lines[:at[t]+1]); st=json.loads(lines[at[t]]); by={str(c['id']):c for c in st['cities']}; res={}
        for name,b in BIN:
            cmd=['nice','-n','15',os.path.abspath(b),'--mirror',q,'--turn',str(t),'--players','6','--victory',goal]
            for x in force+LANE.get(goal,[]): cmd+=['--with',x]
            try: J=json.loads([l for l in subprocess.run(cmd,capture_output=True,text=True,timeout=300).stdout.splitlines() if l.startswith('{')][-1])
            except Exception as x: N[name,'failed']+=1; continue
            N[name,'turns']+=1; res[name]=sorted(json.dumps({k:o.get(k) for k in('kind','subject','verb','x','y')}) for o in J['orders'])
            for o in J['orders']:
                if o['kind']!='produce': continue
                c=by.get(str(o.get('subject'))) or {}; ds=json.dumps(c.get('districts') or [])
                own={'culture':'THEATER' in ds or 'ACROPOLIS' in ds,'religious':'HOLY' in ds or 'LAVRA' in ds}.get(goal,False)
                v=o['verb']; C['p%d %s'%(p,goal),name]['all']+=1
                if v.startswith('PROJECT_'): C['p%d %s'%(p,goal),name][v[8:].replace('ENHANCE_DISTRICT_','')+(' (own district there)' if own else '')]+=1
        if len(res)==2:
            a,b=res.values(); other['same' if a==b else 'changed']+=1
            if a!=b:
                x=[json.loads(o) for o in a if o not in b]; y=[json.loads(o) for o in b if o not in a]
                other['changed, only spare projects' if all(str(o['verb']).startswith('PROJECT_') for o in x+y) else 'changed, more than projects']+=1
        shutil.rmtree(q,ignore_errors=True)
print(dict(N),dict(other))
for k,c in sorted(C.items()): print(*k,'| build orders',c.pop('all'),'|',', '.join('%s %d'%x for x in c.most_common(9)))
