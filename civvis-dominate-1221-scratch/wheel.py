# the game's Random Event Roll against what happened that turn. wheel.py
import re,collections,hashlib,os
G='/private/tmp/claude-501/s/585736061122/scratchpad/games/'; rng=collections.Counter(); pt=collections.Counter(); R=[]
for g in ('all1','ally1','races1','races2','split6b','split6','std1','war1','guard2'):
    p=G+g+'/RandCalls.csv'
    if not os.path.exists(p) or not os.path.exists(G+g+'/Game_RandomEvents.csv'): continue
    rolls=collections.defaultdict(list)
    for l in open(p,errors='ignore'):
        if ', Random Event Roll' in l:
            c=l.split(', '); rolls[int(c[0])].append((int(c[1]),int(c[2])))
    ev=collections.defaultdict(list); row={}
    L=[l.strip() for l in open(G+g+'/Game_RandomEvents.csv',errors='ignore')][1:]
    for i,l in enumerate(L):
        m=re.match(r'(\d+), \d+, -?\d+, ',l)
        if m: row[int(m[1])]=[float(x) for x in l.split(',') if x.strip()]; continue
        k=l.split(', '); 
        if len(k)<4: continue
        if k[1]=='STORM' and i+1<len(L) and 'STORM MOVEMENT' in L[i+1]: continue
        if k[1] in('STORM','DROUGHT','ONEOFF'): ev[int(k[0])].append(k[3])
        elif k[1] in('FLOOD','ERUPTION'): ev[int(k[0])].append(k[1]+re.search(r'Severity ?= ?(\d)',l)[1]+(' '+k[3] if 'LOC_' in l else ''))
    for t,v in rolls.items():
        pt[(g,len(v))]+=1
        for a in v: rng[(g,a[0])]+=1
        R.append((g,t,v,ev.get(t,[]),row.get(t)))
print('ranges',rng.most_common(20)); print('rolls a turn',sorted(pt.items()))

one=[(v[0][1],v[0][0],g,t,[z for z in e if 'Fire' not in z],(int(r[11]),int(r[10]),int(r[13]),int(r[8]),int(r[9])) if r else None) for g,t,v,e,r in R]
print('other ranges',sorted({(g,a,) for x,a,g,t,e,r in one if a not in(2500,5000)})[:60])
import sys
g=sys.argv[1] if len(sys.argv)>1 else 'races1'
print('value range turn events (active, nw, rivers, climate, volcanoes)')
for x in sorted(y for y in one if y[2]==g): print(x[0],x[1],'t%d'%x[3],x[4],x[5])
