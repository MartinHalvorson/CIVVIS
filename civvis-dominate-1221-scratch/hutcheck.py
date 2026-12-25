# does "each kind a player has had counts half as much, again and again" explain the logged village rolls?
import json,glob,collections,os
H=os.path.expanduser('~/civvis-civ6-runs/hotseat/'); G='/private/tmp/claude-501/s/585736061122/scratchpad/games/'
C=['culture','gold','faith','military','science','survivors','diplomacy']; ok=bad=0; missing=collections.Counter()
for r,g in (('single-20261224T214233Z','races1'),('single-20261224T225040Z','races2')):
    who=[]
    for f in sorted(glob.glob(H+r+'/*-p[1-6]/events.jsonl')):
        p=f.split('/')[-2][-1]; prev=0; met={}
        for l in open(f,errors='ignore'):
            if '"kind":"state"' not in l: continue
            e=json.loads(l,strict=False); h=(e.get('historic_moments') or {}).get('MOMENT_GOODY_HUT_TRIGGERED')
            if e.get('minors'): met.setdefault('t',e['turn'])
            if h and h[0]>prev: who+=[(e['turn'],p,met.get('t'))]*(h[0]-prev); prev=h[0]
    L=[l.rstrip('\n').split(', ') for l in open(G+g+'/RandCalls.csv',errors='ignore')]; huts=collections.defaultdict(list)
    for i,c in enumerate(L):
        if len(c)>5 and c[5]=='Choosing a Goody Hut Type' and int(c[1])>800:
            s=[x for x in L[i+1:i+6] if len(x)>5 and x[5]=='Choosing a Sub Type']; huts[int(c[0])].append((int(c[2]),int(c[1]),int(s[0][1])))
    had=collections.defaultdict(collections.Counter)
    for t,p,met in sorted(who,key=lambda x:(x[0],int(x[1]))):
        q=huts.get(t) or huts.get(t-1)
        if not q: print('no roll',t,p); continue
        fits=[]
        for (v,tot,sub) in q:
            for gone in ((),('survivors',),('diplomacy',),('survivors','diplomacy')):
                w=[(c,0 if c in gone or(c=='faith' and t<10) else 800>>had[p][c]) for c in C]
                if sum(x for _,x in w)!=tot: continue
                y=v
                for c,x in w:
                    if y<x: break
                    y-=x
                subs={'culture':(55,70,100,85),'gold':(55,85,100),'faith':(55,85,100),'military':(75,100,20,55),'science':(55,85,100),'survivors':(75,100),'diplomacy':(40,100)}[c]
                if sub in subs: fits.append((c,gone,(v,tot,sub)))
        if fits:
            c,gone,x=fits[0]; q.remove(x); had[p][c]+=1; ok+=1; missing[(gone,'met a city-state' if met and met<=t else 'none met')]+=1; print(g,'t%d p%s %s %s missing %s  first city-state t%s'%(t,p,x,c,gone,met))
        else: bad+=1; print(g,'t%d p%s NO FIT %s had %s'%(t,p,q,dict(had[p])))
print(ok,'fit',bad,'do not',dict(missing))
