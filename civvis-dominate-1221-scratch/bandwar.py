# bandwar.py: every recorded Rock Band turn: whose land it ended in, at war or not, and what happened next
import json,glob,os,collections,re
H=os.path.expanduser('~/civvis-civ6-runs/'); D='/Users/civvis/civvis-dominate-1221-scratch/logs/'
fs=sorted(set(glob.glob(D+'*/events.jsonl')+glob.glob(H+'civvis-t12-*/events.jsonl')+glob.glob(H+'*/civvis-*/events.jsonl')+glob.glob(H+'hotseat/single-20261224T*/*-p[135]/events.jsonl')+glob.glob(H+'hotseat/single-20261224T214233Z/*-p[24]/events.jsonl')))
C=collections.defaultdict(collections.Counter); G=set(); seenrun=set(); W=collections.Counter()
for f in fs:
    r=os.path.basename(os.path.dirname(f))
    if r in seenrun or 'UNIT_ROCK_BAND' not in open(f,errors='ignore').read(): continue
    seenrun.add(r); own={}; prev={}; pt=None
    for l in open(f,errors='ignore'):
        if '"kind":"tiles' in l:
            try: e=json.loads(l)
            except: continue
            for q in e.get('plots') if isinstance(e.get('plots'),list) else []:
                if q.get('o') is not None: own[q['x'],q['y']]=q['o']
        elif '"kind":"state"' in l:
            try: e=json.loads(l)
            except: continue
            if e.get('frame') or e['turn']==pt: continue
            pt=t=e['turn']; war={x['player'] for x in e['rivals'] if x.get('at_war')}; riv={x['player'] for x in e['rivals']}; home={(c['x'],c['y']) for c in e['cities']}; now={}
            for u in e['units']:
                if u['kind']!='UNIT_ROCK_BAND': continue
                o=own.get((u['x'],u['y']),-1); now[u['id']]=dict(p=(u['x'],u['y']),land='enemy land' if o in war else 'land at peace' if o in riv else 'own or no land',a=u.get('album_sales') or 0,m=u['max_moves'])
            for i,b in prev.items():
                if b['t']!=t-1: continue
                n=now.get(i); k=b['land']; C[k]['band-turns']+=1
                if n is None: C[k]['gone']+=1; continue
                if n['a']>b['a']: C[k]['played']+=1
                dx=abs(n['p'][0]-b['p'][0]); dx=min(dx,74-dx) if dx>37 else dx; d=max(dx,abs(n['p'][1]-b['p'][1]))
                if n['p'] in home and d>b['m']-0 and n['a']==b['a']: C[k]['sent home']+=1; G.add(r)
                elif n['p'] in home and b['p'] not in home and k!='own or no land': C[k]['back in a city, near']+=1
            prev={i:dict(b,t=t) for i,b in now.items()}
print(len(seenrun),'seats with bands;',len(G),'with a band sent home')
for k,c in C.items(): print('%-16s'%k,dict(c))
