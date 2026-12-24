import json,glob,os,collections,sys
H=os.path.expanduser('~/civvis-civ6-runs/hotseat/'); D=os.path.expanduser('~/civvis-dominate-1221-scratch/logs/')
def run(f,tag):
    cl={}; done=set(); placed={}; menu={}; flood={}; gone={}; climate={}; sci={}; bar=set(); last=0
    for l in open(f,errors='ignore'):
        if '"kind":"tiles"' in l or '"kind": "tiles"' in l:
            for p in json.loads(l)['plots']: cl[(p['x'],p['y'])]=p.get('cl',-1)
            continue
        if '"kind":"state"' not in l and '"kind": "state"' not in l: continue
        try:e=json.loads(l)
        except:continue
        t=e['turn']
        if e.get('frame') or t in done: continue
        done.add(t); last=t; c0=e.get('climate') or {}; climate.setdefault(c0.get('level'),t); sci[t]=e.get('science')
        ids={c['id'] for c in e['cities']}; now=set()
        for c in e['cities']:
            if 'BUILDING_FLOOD_BARRIER' in c['buildings']: bar.add(c['id'])
            for b in c['buildable']:
                if b['t'].startswith('DISTRICT') and b.get('s'): menu[(c['id'],b['t'])]=(t,b['s'])
            for d in c.get('districts') or []:
                k=(c['id'],d['type'],d['x'],d['y']); now.add(k)
                if d['type'] in('DISTRICT_CITY_CENTER','DISTRICT_WONDER','DISTRICT_HARBOR','DISTRICT_WATER_ENTERTAINMENT_COMPLEX','DISTRICT_CANAL','DISTRICT_ROYAL_NAVY_DOCKYARD','DISTRICT_COTHON'): continue
                if k not in placed: placed[k]=(t,c['name'],menu.get((c['id'],d['type'])))
                if d.get('pillaged') and cl.get(k[2:],-1)>=0 and (c0.get('level') or 0)>=3: flood.setdefault(k,t)
        for k in placed:
            if k not in now and k[0] in ids and k not in gone: gone[k]=t
    return dict(tag=tag,cl=cl,placed=placed,flood=flood,gone=gone,climate=climate,sci=sci,bar=bar,last=last)
def rep(files,name,detail):
    N=collections.Counter(); fam=collections.Counter(); famlost=collections.Counter(); scl=[]; ph=[]
    for f,tag in files:
        r=run(f,tag); cl=r['cl']; N['games']+=1; ph.append({k:v for k,v in r['climate'].items() if k in(3,5,8)}|{'last':r['last']})
        low=[k for k in r['placed'] if cl.get(k[2:],-1)>=0]
        N['districts']+=len(r['placed']); N['on low ground']+=len(low)
        for k in low:
            t,nm,m=r['placed'][k]; fam[k[1][9:]]+=1
            dry=None
            if m: dry=[(s['x'],s['y']) for s in m[1] if cl.get((s['x'],s['y']),-1)<0 and (s['x'],s['y'])!=k[2:]]
            st='unknown menu' if m is None else('dry site offered' if dry else 'no dry site'); N['low: '+st]+=1
            fl=r['flood'].get(k); g=r['gone'].get(k)
            if fl or g: N['flooded or sunk']+=1; famlost[k[1][9:]]+=1; N['flooded or sunk: '+st]+=1
            if g: N['sunk']+=1
            if detail: print('  ',tag,nm,k[1][9:],k[2:],'band',cl[k[2:]],'built/placed t%d'%t,st,len(dry or []),'flooded',fl,'sunk',g)
    print(name,dict(N)); print('   by type on low ground',fam.most_common(14)); print('   flooded or sunk',famlost.most_common(14)); 
    return ph
b=[(f,f.split('/')[-2][-9:]) for f in sorted(glob.glob(D+'*/events.jsonl'))]
b=b[:int(sys.argv[1])]
ph=rep(b,'own seat',False)
import statistics as S
for k in(3,5,8):
    v=[p[k] for p in ph if k in p]; print('phase',k,'reached in',len(v),'of',len(ph),'median turn',S.median(v) if v else None)
print('last turn median',S.median(p['last'] for p in ph))
