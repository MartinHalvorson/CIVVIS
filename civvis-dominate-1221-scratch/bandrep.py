# bandrep.py OUT FROM TO SEATS NAME=BINARY...: per turn, what each build does with its Rock Bands and its Faith
import json,os,subprocess,sys,shutil,glob,collections
SC='/private/tmp/claude-501/s/719078241382/scratchpad/'; OUT,FROM,TO=sys.argv[1],int(sys.argv[2]),int(sys.argv[3]); SEATS=[int(x) for x in sys.argv[4].split(',')]
BIN=[a.split('=') for a in sys.argv[5:]]; G=os.path.expanduser('~/civvis-civ6-runs/hotseat/single-20261224T214233Z')
GOAL={1:'culture',2:'diplomatic',3:'religious',4:'science',5:'culture'}
rd=lambda p:[t for l in open(p) for t in l.split('#')[0].replace(',',' ').split()]
force=rd('/Users/civvis/CIVVIS/deploy/live-force-on.txt'); T=collections.defaultdict(collections.Counter)
for p in SEATS:
    goal=GOAL[p]; fx=force+rd('/Users/civvis/CIVVIS/deploy/lane-force-on/%s.txt'%goal); d=glob.glob(G+'/*-p%d'%p)[0]; L=open(d+'/events.jsonl',errors='ignore').read().splitlines(True); own={}; seen=set()
    for i,l in enumerate(L):
        if '"kind":"tiles' in l:
            try: e=json.loads(l)
            except: continue
            for k in e.get('plots') if isinstance(e.get('plots'),list) else []:
                if k.get('o') is not None: own[k['x'],k['y']]=k['o']
            continue
        if '"kind":"state"' not in l: continue
        try: e=json.loads(l)
        except: continue
        t=e['turn']
        if e.get('frame') or t in seen or not FROM<=t<=TO: continue
        seen.add(t); war={r['player'] for r in e['rivals'] if r.get('at_war')}; riv={r['player'] for r in e['rivals']}; B={u['id']:u for u in e['units'] if u['kind']=='UNIT_ROCK_BAND'}
        land=lambda x,y:(lambda o:'enemy%s'%o if o in war else 'peace%s'%o if o in riv else 'own')(own.get((x,y),-1))
        q=SC+OUT+'/p%d-%d'%(p,t); shutil.rmtree(q,ignore_errors=True); os.makedirs(q)
        for m in os.listdir(d):
            if m!='events.jsonl': os.symlink(d+'/'+m,q+'/'+m)
        open(q+'/events.jsonl','w').writelines(L[:i+1]); row=[]
        for name,b in BIN:
            cmd=['nice','-n','15',os.path.abspath(b),'--mirror',q,'--turn',str(t),'--players','6','--victory',goal]
            for x in fx: cmd+=['--with',x]
            r=subprocess.run(cmd,capture_output=True,text=True)
            try: J=json.loads([z for z in r.stdout.splitlines() if z.startswith('{')][-1])
            except Exception: row.append(name+' FAILED '+r.stderr[-200:]); continue
            buys=collections.Counter(o['verb'] for o in J['orders'] if 'ROCK_BAND' in str(o.get('verb')) or 'NATURALIST' in str(o.get('verb')) or (o['kind'] in('purchase','buy','faith_purchase')))
            last={}
            for o in J['orders']:
                if o.get('subject') in B: last.setdefault(o['subject'],[]).append(o)
            mv=[]
            for u,os_ in last.items():
                z=[o for o in os_ if 'TOURISM_BOMB' in str(o['verb'])]; w=[o for o in os_ if 'MOVE' in str(o['verb'])]
                if z: mv.append('%s plays'%(u%1000)); T[p,name]['plays']+=1
                elif w and w[-1].get('x') is not None: a=land(w[-1]['x'],w[-1]['y']); mv.append('%s->%s'%(u%1000,a)); T[p,name]['ends in '+a.rstrip('0123456789')]+=1
                else: mv.append('%s %s'%(u%1000,os_[-1]['verb']))
            for k,v in buys.items(): T[p,name]['buy '+k]+=v
            row.append('%s: %s %s'%(name,dict(buys),mv))
        print('p%d t%d faith %d war %s bands %s'%(p,t,e['faith'],sorted(war),[(u%1000,land(B[u]['x'],B[u]['y'])) for u in B])); [print('    ',r) for r in row]; sys.stdout.flush(); shutil.rmtree(q,ignore_errors=True)
for k,c in sorted(T.items()): print(k,dict(c))
